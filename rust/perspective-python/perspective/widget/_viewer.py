#  ┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
#  ┃ ██████ ██████ ██████       █      █      █      █      █ █▄  ▀███ █       ┃
#  ┃ ▄▄▄▄▄█ █▄▄▄▄▄ ▄▄▄▄▄█  ▀▀▀▀▀█▀▀▀▀▀ █ ▀▀▀▀▀█ ████████▌▐███ ███▄  ▀█ █ ▀▀▀▀▀ ┃
#  ┃ █▀▀▀▀▀ █▀▀▀▀▀ █▀██▀▀ ▄▄▄▄▄ █ ▄▄▄▄▄█ ▄▄▄▄▄█ ████████▌▐███ █████▄   █ ▄▄▄▄▄ ┃
#  ┃ █      ██████ █  ▀█▄       █ ██████      █      ███▌▐███ ███████▄ █       ┃
#  ┣━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┫
#  ┃ Copyright (c) 2017, the Perspective Authors.                              ┃
#  ┃ ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌ ┃
#  ┃ This file is part of the Perspective library, distributed under the terms ┃
#  ┃ of the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0). ┃
#  ┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛

from __future__ import annotations

import asyncio
import contextlib
import copy
import inspect
import logging
import pathlib
import threading
import weakref
from asyncio import Future
from collections.abc import Awaitable, Callable, Iterator
from typing import TYPE_CHECKING, Any, Literal, Unpack, get_args, overload
from uuid import uuid4

import anywidget
from traitlets.traitlets import Dict, List, Unicode, default

from perspective import (
    AsyncClient,
    AsyncServer,
    Client,
    PerspectiveError,
    ProxySession,
    Server,
    Table,
)
from perspective.types import (
    ColumnConfigDefaultsSlot,
    ColumnType,
    JsonValue,
    PluginConfigDefaultsSlot,
    ServerMetadata,
    TableMetadata,
    ViewerConfigUpdate,
    WorkspaceConfig,
    WorkspaceConfigUpdate,
)

from . import _export, _transport
from ._calls import ViewerCalls, _options
from ._transport import Call, Reply, View

if TYPE_CHECKING:
    from typing_extensions import Self

ViewerEvent = Literal[
    "perspective-click",
    "perspective-select",
    "perspective-global-filter",
    "perspective-workspace-update",
]

_STATIC = pathlib.Path(__file__).parent / "static"

_LOG = logging.getLogger(__name__)

_HANDLES = (AsyncClient, AsyncServer, Client, Server, Table)

_LOCK = threading.RLock()

_PANEL_KEYS = frozenset(ViewerConfigUpdate.__annotations__)

_WORKSPACE_KEYS = frozenset(WorkspaceConfigUpdate.__annotations__)

_VIEWERS: weakref.WeakSet[PerspectiveViewer] = weakref.WeakSet()

_DEFAULTS: list[dict[str, Any]] = []

_STATIC_CALLS: list[Call] = []

_transport.track_cells()


class PerspectiveViewer(ViewerCalls, anywidget.AnyWidget):
    """A `<perspective-viewer>` in a notebook, with the element's own API.

    Methods which run in the browser send their call immediately and return a
    future of its reply, which can be awaited or ignored. Calls made before the
    viewer is displayed are sent once it is.

    # Examples

    >>> client = perspective.Server().new_local_client()
    >>> client.table({"region": ["East", "West"], "sales": [1, 2]}, name="orders")
    >>> viewer = PerspectiveViewer()
    >>> viewer.load(client)
    >>> viewer.restore({"table": "orders", "group_by": ["region"]})
    >>> viewer
    """

    _esm = _STATIC / "perspective-anywidget.js"
    _css = _STATIC / "perspective-anywidget.css"

    workspace = Dict(read_only=True).tag(sync=True)
    environment = Dict(read_only=True).tag(sync=True)
    clients = List(read_only=True).tag(sync=True)
    config_defaults = List(read_only=True).tag(sync=True)
    channel = Unicode(None, allow_none=True, read_only=True).tag(sync=True)
    widget_id = Unicode(read_only=True).tag(sync=True)

    if TYPE_CHECKING:

        def __new__(cls, *args: object, **kwargs: Any) -> Self: ...

    _initial_workspace: dict[str, Any] = {}

    def __init__(self) -> None:
        """Create an empty viewer, to `load` and `restore`."""
        self._loop = _transport.running_loop()
        self._loaded: dict[str, Client | AsyncClient] = {}
        self._views: dict[str, View] = {}
        self._pending: dict[str, Call] = {}
        self._callbacks: dict[str, list[Callable[[Any], object]]] = {}
        self._tasks: set[asyncio.Future[Any]] = set()
        self._displayed = False
        self._closed = False
        self._browser_channel = _transport.open_browser_channel(self._receive)
        super().__init__()
        with _LOCK:
            _VIEWERS.add(self)

    @default("workspace")
    def _default_workspace(self) -> dict[str, Any]:
        return dict(self._initial_workspace)

    @default("config_defaults")
    def _default_config_defaults(self) -> list[dict[str, Any]]:
        return list(_DEFAULTS)

    @default("widget_id")
    def _default_widget_id(self) -> str:
        return uuid4().hex

    @default("channel")
    def _default_channel(self) -> str | None:
        return self._browser_channel.name if self._browser_channel else None

    def load(
        self, client: Client | Table, *, mirror: list[str] | None = None
    ) -> Future[None]:
        """Load a `Client`, making the tables it hosts available to panels by
        name, in addition to those already loaded.

        # Arguments

        -   `client`: A `Client`, or a `Table` to load the client of and show in
            the active panel.
        -   `mirror`: The names of tables to replicate in the browser, which then
            queries its replicas rather than this kernel. Only mirrored tables
            are available to panels, and loading the client again adds to them.
        """
        source: Any = client
        table = source.get_name() if isinstance(source, Table) else None
        if isinstance(source, Table):
            source = source.get_client()
        elif not isinstance(source, (Client, AsyncClient)):
            raise TypeError(
                f"`load` takes a `Client` or a `Table`, not `{type(source).__name__}`; "
                "use `server.new_local_client()` for a `Server`, or "
                "`await table.get_client()` for an `AsyncTable`."
            )

        name = source.get_name()
        entries = {x["name"]: x for x in self.clients}
        held = entries.get(name)
        if held is not None and self._loaded[name] != source:
            raise ValueError(f"Another client named `{name}` is already loaded.")

        names = None if mirror is None else list(mirror)
        if names is not None and table is not None:
            names.append(table)

        if held is not None and (held["mirror"] is None) != (names is None):
            raise ValueError(
                f"`{name}` is already loaded {'with' if names is None else 'without'} `mirror`."
            )

        if names is not None:
            names = list(dict.fromkeys([*(held or {}).get("mirror", ()), *names]))

        entry = {"name": name, "mirror": names}
        self._loaded[name] = source
        self.set_trait("clients", list({**entries, name: entry}.values()))
        if table is None:
            return self._send_call("load", [entry], target="clients")

        return self._send_call("load_table", [entry, table], target="clients")

    def eject(self, *, client: str) -> Future[None]:
        """Remove a loaded client by name, and the panels which use it."""
        self.get_client(client)
        del self._loaded[client]
        self.set_trait("clients", [x for x in self.clients if x["name"] != client])
        return self._send_call("eject", [client], target="clients")

    def get_client(self, name: str) -> Client:
        """The loaded client named `name`."""
        client: Any = self._loaded.get(name)
        if client is None:
            raise ValueError(f"No client named `{name}` is loaded.")

        return client

    def get_table(self, name: str, *, client: str) -> Table:
        """The table a loaded client hosts as `name`, or a coroutine of it when
        the client is an `AsyncClient`."""
        return self.get_client(client).open_table(name)

    def get_server_metadata(self, *, client: str) -> ServerMetadata:
        """The metadata of the server a loaded client is connected to, or a
        coroutine of it when the client is an `AsyncClient`."""
        return self.get_client(client).get_server_metadata()

    def get_hosted_table_metadata(self, *, client: str) -> dict[str, TableMetadata]:
        """The metadata of every table a loaded client hosts, or a coroutine of
        it when the client is an `AsyncClient`."""
        return self.get_client(client).get_hosted_table_metadata()

    def get_table_metadata(self, name: str, *, client: str) -> TableMetadata:
        """The metadata of one table a loaded client hosts, or a coroutine of it
        when the client is an `AsyncClient`."""
        table: Any = self.get_table(name, client=client)

        async def metadata() -> TableMetadata:
            return await (await table).metadata()

        result: Any = metadata() if inspect.isawaitable(table) else table.metadata()
        return result

    def save_workspace(self) -> WorkspaceConfig:
        """The viewer's current workspace, including the effect of every call
        already awaited, which `restore_workspace` accepts."""
        workspace: Any = copy.deepcopy(self.workspace)
        return workspace

    @staticmethod
    def set_plugin_config_defaults(
        defaults: dict[str, JsonValue] | None, *, plugin: str | None = None
    ) -> Future[None]:
        """Merge `defaults` into the `plugin_config` defaults of every viewer,
        limited to one plugin when `plugin` is set; `None` resets them."""
        return _set_defaults(
            "setPluginConfigDefaults", defaults, _options(plugin=plugin)
        )

    @staticmethod
    def set_column_config_defaults(
        defaults: dict[str, JsonValue] | None,
        *,
        plugin: str | None = None,
        type: ColumnType | None = None,
    ) -> Future[None]:
        """Merge `defaults` into the `columns_config` defaults of every column of
        every viewer, limited to one plugin or column type when set; `None`
        resets them."""
        return _set_defaults(
            "setColumnConfigDefaults", defaults, _options(plugin=plugin, type=type)
        )

    @staticmethod
    def get_plugin_config_defaults() -> Future[list[PluginConfigDefaultsSlot]]:
        """The `plugin_config` defaults in effect in the browser."""
        return _static_call("getPluginConfigDefaults", [], target="class")

    @staticmethod
    def get_column_config_defaults() -> Future[list[ColumnConfigDefaultsSlot]]:
        """The `columns_config` defaults in effect in the browser."""
        return _static_call("getColumnConfigDefaults", [], target="class")

    def on(
        self,
        event: ViewerEvent,
        callback: Callable[[Any], object | Awaitable[object]],
    ) -> None:
        """Call `callback` with the `detail` of each `event` the element
        dispatches, `None` for `perspective-workspace-update`."""
        if event not in get_args(ViewerEvent):
            names = ", ".join(f"`{x}`" for x in get_args(ViewerEvent))
            raise ValueError(f"Unknown event `{event}`, expected one of {names}.")

        self._callbacks.setdefault(event, []).append(callback)

    def close(self) -> None:
        """Remove the viewer from the notebook, rejecting the calls it has not
        replied to."""
        if not getattr(self, "_closed", True):
            with _LOCK:
                self._closed = True
                views, pending = list(self._views.values()), list(self._pending.values())
                self._views.clear()
                self._pending.clear()

            for call in pending:
                call.reject(RuntimeError("The `PerspectiveViewer` was closed."))

            for view in views:
                _close_sessions(view)

            if self._browser_channel is not None:
                self._browser_channel.close()

        super().close()

    def _repr_mimebundle_(self, **kwargs: Any) -> Any:
        self._displayed = True
        bundle = super()._repr_mimebundle_(**kwargs)
        if bundle is None or not _export.enabled():
            return bundle

        with _LOCK:
            queued = [x.message for x in self._pending.values() if not x.views]

        html = _export.render(
            self.model_id, self._loaded, list(_DEFAULTS), self.workspace, queued
        )

        data, metadata = bundle
        return {**data, "text/html": html}, metadata

    @contextlib.contextmanager
    def _close_on_error(self) -> Iterator[None]:
        try:
            yield
        except BaseException:
            self.close()
            raise

    def _load_sources(self, sources: tuple[object, ...]) -> Table | None:
        """Load the client of each of `sources`, returning the first table."""
        loaded: list[Any] = []
        host = None
        for source in sources:
            if not isinstance(source, _HANDLES):
                host = host or Server().new_local_client()
                source = host.table(source)

            loaded.append(source)

        clients = [x.get_client() if isinstance(x, Table) else x for x in loaded]
        for client in dict.fromkeys(clients):
            self.load(client)

        return next((x for x in loaded if isinstance(x, Table)), None)

    def _call(self, method: str, *args: object, newest: bool = False) -> Future[Any]:
        return self._send_call(method, list(args), newest=newest)

    def _send_call(
        self,
        method: str,
        args: list[Any],
        *,
        target: str | None = None,
        newest: bool = False,
    ) -> Future[Any]:
        if self._closed:
            raise RuntimeError("The `PerspectiveViewer` is closed.")

        running = _transport.running_loop()
        self._loop = self._loop or running
        reply = Reply(method, self._guard, running or _require_loop(self._loop))
        call = Call(reply, _message(method, args, target), newest)
        with _LOCK:
            self._post_call(call)

        return reply

    def _post_call(self, call: Call) -> None:
        self._pending[call.message["id"]] = call
        if not self._views:
            return

        message = call.message
        call.views = set(self._views)
        if call.newest:
            newest = list(self._views)[-1]
            call.views = {newest}
            message = {**message, "view": newest}

        try:
            self.send(message)
        except Exception:
            del self._pending[call.message["id"]]
            raise

    async def _guard(self, future: asyncio.Future[Any]) -> None:
        await _transport.guard(
            future, lambda: list(self._views.values()), lambda: self._displayed
        )

    def _handle_custom_msg(self, content: Any, buffers: Any) -> None:
        if isinstance(content, dict) and "view" in content:
            self._receive(content, buffers)
        else:
            super()._handle_custom_msg(content, buffers)

    def _receive(self, message: dict[str, Any], buffers: list[Any]) -> None:
        kind, view = message["type"], message["view"]
        if self._closed:
            return
        elif kind == "batch":
            self._on_batch(view, message, buffers)
        elif kind == "data":
            self._on_data(view, message["client"], bytes(buffers[0]))
        elif kind == "hangup":
            self._on_hangup(view, message["client"])
        elif kind == "connect":
            self._on_connect(view)
        else:
            self._on_loop(self._on_message, message, buffers)

    def _on_batch(self, id: str, batch: dict[str, Any], buffers: list[Any]) -> None:
        """Receive several messages sent as one, confirming their arrival first.

        VS Code's Jupyter extension drops a message sent while it is writing
        another, so in VS Code the browser sends a batch only once the last is
        confirmed; see `OUTBOX` in `packages/anywidget/src/js/index.js`.
        """
        self.send({"type": "received", "view": id, "id": batch["id"]})
        start = 0
        for message in batch["messages"]:
            end = start + message["buffers"]
            try:
                self._receive({**message, "view": id}, buffers[start:end])
            except Exception:
                self.log.exception("Failed to handle a `%s` message", message["type"])

            start = end

    def _on_loop(self, callback: Callable[..., None], *args: object) -> None:
        loop = self._loop
        if loop is None or loop.is_closed() or loop is _transport.running_loop():
            callback(*args)
        else:
            loop.call_soon_threadsafe(callback, *args)

    def _on_connect(self, id: str) -> None:
        with _LOCK:
            self._views[id] = View(id, _transport.replies_mid_cell())
            queued = [x for x in self._pending.values() if not x.views]
            queued += _STATIC_CALLS
            _STATIC_CALLS.clear()
            for call in queued:
                try:
                    self._post_call(call)
                except Exception as error:
                    call.reject(error)

        self._on_loop(_transport.notify_connected)

    def _on_data(self, id: str, client: str, request: bytes) -> None:
        with _LOCK:
            view = self._views.get(id)
            if view is None:
                return

            if client not in view.sessions:
                if client not in self._loaded:
                    return

                view.sessions[client] = ProxySession(
                    self._loaded[client],
                    lambda response: self.send(
                        {"type": "data", "view": id, "client": client}, [response]
                    ),
                )

            session = view.sessions[client]

        if _transport.running_loop() is None:
            session.handle_request(request)
        else:
            self._spawn(session.handle_request_async(request))

    def _on_hangup(self, id: str, client: str) -> None:
        with _LOCK:
            view = self._views.get(id)
            session = view.sessions.pop(client, None) if view else None

        if session is not None:
            session.close()

    def _on_message(self, message: dict[str, Any], buffers: list[Any]) -> None:
        kind = message["type"]
        if self._closed:
            return
        elif kind == "reply":
            self._on_reply(message, buffers)
        elif kind == "closed":
            self._on_closed(message["view"])
        elif kind == "event":
            self._on_event(message["event"], message["detail"])
        elif kind == "workspace":
            self._on_workspace(message)
        elif kind == "environment":
            self.set_trait(kind, message["value"])

    def _on_workspace(self, message: dict[str, Any]) -> None:
        """Keep the workspace of the view which changed last, and send it to the
        others."""
        source, value = message["view"], message["value"]
        self.set_trait("workspace", value)
        self.send({"type": "confirm", "view": source, "id": message["id"]})
        for id in list(self._views):
            if id != source:
                self.send({"type": "workspace", "view": id, "value": value})

    def _on_reply(self, message: dict[str, Any], buffers: list[Any]) -> None:
        with _LOCK:
            call = self._pending.pop(message["id"], None)

        if call is None:
            return
        elif "error" in message:
            if call.on_error is not None:
                call.on_error()

            call.reject(PerspectiveError(message["error"]))
        elif message.get("binary"):
            call.resolve(bytes(buffers[0]))
        else:
            call.resolve(message["value"])

    def _on_closed(self, id: str) -> None:
        lost = []
        with _LOCK:
            view = self._views.pop(id, None)
            for key, call in list(self._pending.items()):
                if id in call.views:
                    call.views.discard(id)
                    if not call.views:
                        lost.append(self._pending.pop(key))

        for call in lost:
            call.reject(RuntimeError("The view closed before it replied."))

        if view is not None:
            _close_sessions(view)

    def _on_event(self, event: str, detail: object) -> None:
        for callback in list(self._callbacks.get(event, ())):
            try:
                result = callback(detail)
                if inspect.isawaitable(result):
                    self._spawn(result)
            except Exception:
                _LOG.exception("A `%s` callback failed", event)

    def _spawn(self, awaitable: Awaitable[object]) -> None:
        task = asyncio.ensure_future(awaitable)
        self._tasks.add(task)
        task.add_done_callback(self._on_task_done)

    def _on_task_done(self, task: asyncio.Future[Any]) -> None:
        self._tasks.discard(task)
        error = None if task.cancelled() else task.exception()
        if error is not None:
            _LOG.error("A `PerspectiveViewer` task failed", exc_info=error)


class PerspectivePanel(PerspectiveViewer):
    """A `PerspectiveViewer` created with one panel.

    # Examples

    >>> PerspectivePanel(df, plugin="Y Bar", group_by=["region"])

    >>> PerspectivePanel(client, table="orders", columns=["sales"])
    """

    def __init__(
        self,
        source: object,
        /,
        *sources: object,
        **config: Unpack[ViewerConfigUpdate],
    ) -> None:
        """Create a viewer which loads each source and shows one panel.

        # Arguments

        -   `source`, `sources`: Each a `Client` or a `Table` to load, or data in
            any format `Client.table` accepts, which is hosted for this viewer
            alone.
        -   `config`: The panel's config, as `restore` takes it. `table` names a
            table one of the sources hosts, and is the first `Table` or data
            source when omitted.
        """
        super().__init__()
        with self._close_on_error():
            first = self._load_sources((source, *sources))
            if config.get("table") is None:
                if first is None:
                    raise ValueError(
                        "`PerspectivePanel` needs a `table` to show, by name, when "
                        "every source is a `Client`."
                    )

                config["table"] = first.get_name()
                if len(self.clients) > 1:
                    config["client"] = first.get_client().get_name()

            self.restore(config)


class PerspectiveWorkspace(PerspectiveViewer):
    """A `PerspectiveViewer` created with a workspace of panels.

    # Examples

    >>> PerspectiveWorkspace(
    ...     client,
    ...     panels={"one": {"table": "orders"}},
    ...     layout={"type": "tab-layout", "tabs": ["one"]},
    ... )

    >>> PerspectiveWorkspace(client, **viewer.save_workspace())
    """

    @overload
    def __init__(
        self, *sources: object, **config: Unpack[WorkspaceConfigUpdate]
    ) -> None: ...

    @overload
    def __init__(self, *sources: object, **config: Unpack[WorkspaceConfig]) -> None: ...

    def __init__(self, *sources: object, **config: Any) -> None:
        """Create a viewer which loads each of `sources` and shows a workspace.

        # Arguments

        -   `sources`: Each a `Client` or a `Table` to load, or data in any
            format `Client.table` accepts, which is hosted for this viewer alone.
        -   `config`: The workspace, as `restore_workspace` takes it, shown once
            a client is loaded. Only the `panels` which `layout` places are
            shown, and it places none when omitted.
        """
        self._initial_workspace = {"layout": {}, **config}
        super().__init__()
        with self._close_on_error():
            self._load_sources(sources)


@overload
def show(
    source: object, /, *sources: object, **config: Unpack[ViewerConfigUpdate]
) -> PerspectiveViewer: ...


@overload
def show(
    *sources: object, **config: Unpack[WorkspaceConfigUpdate]
) -> PerspectiveViewer: ...


@overload
def show(*sources: object, **config: Unpack[WorkspaceConfig]) -> PerspectiveViewer: ...


def show(*sources: object, **config: Any) -> PerspectiveViewer:
    """Create a `PerspectivePanel` or a `PerspectiveWorkspace`, whichever takes
    these arguments.

    # Arguments

    -   `sources`: Each a `Client` or a `Table` to load, or data in any format
        `Client.table` accepts, which is hosted for this viewer alone.
    -   `config`: The options of a panel, or of a workspace, but not of both.
        With neither, or only those they share (`theme` and `version`), a
        `Table` or data source is shown in a panel, and `Client`s alone are
        loaded into an empty workspace.

    # Examples

    >>> show(df, plugin="Y Bar", group_by=["region"])

    >>> show(client, table="orders")

    >>> show(client, **viewer.save_workspace())
    """
    panel = sorted(config.keys() & (_PANEL_KEYS - _WORKSPACE_KEYS))
    workspace = sorted(config.keys() & (_WORKSPACE_KEYS - _PANEL_KEYS))
    if panel and workspace:
        raise TypeError(
            f"`show` takes the options of a panel ({', '.join(panel)}) or of a "
            f"workspace ({', '.join(workspace)}), not both; the options of a "
            "workspace's panel go in `panels`."
        )

    only_clients = all(isinstance(x, (AsyncClient, Client)) for x in sources)
    if workspace or (only_clients and config.keys() <= _WORKSPACE_KEYS):
        return PerspectiveWorkspace(*sources, **config)

    return PerspectivePanel(*sources, **config)


def _message(method: str, args: list[Any], target: str | None) -> dict[str, Any]:
    message = {"type": "call", "id": uuid4().hex, "method": method, "args": args}
    return message if target is None else {**message, "target": target}


def _require_loop(
    loop: asyncio.AbstractEventLoop | None,
) -> asyncio.AbstractEventLoop:
    return loop or asyncio.get_running_loop()


def _close_sessions(view: View) -> None:
    for session in view.sessions.values():
        session.close()

    view.sessions.clear()


async def _guard_static(future: asyncio.Future[Any]) -> None:
    await _transport.guard(
        future,
        lambda: [view for viewer in _VIEWERS for view in viewer._views.values()],
        lambda: any(viewer._displayed for viewer in _VIEWERS),
    )


def _static_call(
    method: str,
    args: list[Any],
    *,
    target: str,
    on_error: Callable[[], None] | None = None,
) -> Future[Any]:
    with _LOCK:
        viewer = next((x for x in _VIEWERS if x._views), None)
        loop = _transport.running_loop() or (viewer._loop if viewer else None)
        reply = Reply(method, _guard_static, _require_loop(loop))
        call = Call(reply, _message(method, args, target), True, on_error)
        if viewer is None:
            _STATIC_CALLS.append(call)
        else:
            viewer._post_call(call)

    return reply


def _set_defaults(
    method: str, defaults: dict[str, JsonValue] | None, options: dict[str, object]
) -> Future[None]:
    entry = {"id": uuid4().hex, "method": method, "args": [defaults, options]}

    def remove() -> None:
        _DEFAULTS.remove(entry)
        _sync_defaults()

    reply = _static_call(method, [entry], target="defaults", on_error=remove)
    _DEFAULTS.append(entry)
    _sync_defaults()
    return reply


def _sync_defaults() -> None:
    for viewer in list(_VIEWERS):
        viewer.set_trait("config_defaults", list(_DEFAULTS))
