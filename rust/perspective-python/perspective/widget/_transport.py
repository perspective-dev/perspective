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
import json
import sys
import threading
import warnings
from collections.abc import Callable, Coroutine, Generator, Iterable
from dataclasses import dataclass, field
from typing import Any

from perspective import ProxySession

CONNECT_TIMEOUT = 30.0

_PYODIDE = sys.platform == "emscripten"

_REQUIREMENTS = (
    "Awaiting a browser reply in the cell that made the call needs ipykernel 7.4 or "
    "later, or ipykernel 7 with JupyterLab 4.4.4 or later, or JupyterLite. Await the "
    "same future in a later cell instead."
)

_cell_task: asyncio.Task[Any] | None = None

_connect_waiters: set[asyncio.Future[None]] = set()


def _track_cell(*_: object) -> None:
    global _cell_task
    try:
        _cell_task = asyncio.current_task()
    except RuntimeError:
        _cell_task = None


def track_cells() -> None:
    """Record the task of each IPython cell as it starts."""
    ipython = sys.modules.get("IPython")
    shell = ipython.get_ipython() if ipython is not None else None
    if shell is not None:
        _track_cell()
        shell.events.register("pre_run_cell", _track_cell)


def _kernel_version() -> tuple[int, ...]:
    kernel = sys.modules.get("ipykernel")
    return tuple(getattr(kernel, "version_info", ())[:2])


def replies_mid_cell() -> bool:
    """Whether a browser message arriving on this thread, as the caller's just
    did, could arrive while a cell runs."""
    version = _kernel_version()
    if _PYODIDE or version >= (7, 4):
        return True

    on_main_thread = threading.current_thread() is threading.main_thread()
    return version >= (7,) and not on_main_thread


@dataclass
class View:
    """One live browser view of a widget."""

    id: str
    unblocked: bool
    sessions: dict[str, ProxySession] = field(default_factory=dict)


async def guard(
    future: asyncio.Future[Any],
    views: Callable[[], Iterable[View]],
    displayed: Callable[[], bool],
) -> None:
    """Wait until a view can resolve `future` while this cell runs, raising when
    none will."""
    version = _kernel_version()
    if version and version < (7,):
        raise RuntimeError(_REQUIREMENTS)

    loop = asyncio.get_running_loop()
    deadline = loop.time() + CONNECT_TIMEOUT
    while not future.done():
        live = list(views())
        if any(view.unblocked for view in live):
            return
        elif live:
            raise RuntimeError(_REQUIREMENTS)
        elif not displayed():
            raise RuntimeError(
                "No view of this `PerspectiveViewer` is displayed to reply; "
                "`display()` it before awaiting this call."
            )

        remaining = deadline - loop.time()
        if remaining <= 0:
            raise RuntimeError(
                f"No view connected within {CONNECT_TIMEOUT:g} seconds. {_REQUIREMENTS}"
            )

        waiter: asyncio.Future[None] = loop.create_future()
        _connect_waiters.add(waiter)
        try:
            await asyncio.wait(
                [future, waiter],
                timeout=remaining,
                return_when=asyncio.FIRST_COMPLETED,
            )
        finally:
            _connect_waiters.discard(waiter)


def running_loop() -> asyncio.AbstractEventLoop | None:
    """The event loop running in this thread, if any."""
    try:
        return asyncio.get_running_loop()
    except RuntimeError:
        return None


def notify_connected() -> None:
    """Wake every `guard` waiting for a view."""
    for waiter in list(_connect_waiters):
        if not waiter.done():
            waiter.set_result(None)


class Reply(asyncio.Future):
    """The future of a call's reply, which raises rather than deadlocks when
    awaited by a cell its reply cannot reach."""

    def __init__(
        self,
        method: str,
        check: Callable[[asyncio.Future[Any]], Coroutine[Any, Any, None]],
        loop: asyncio.AbstractEventLoop,
    ):
        super().__init__(loop=loop)
        self._method = method
        self._check = check
        self.add_done_callback(_warn_unretrieved)

    def __await__(self) -> Generator[Any, None, Any]:
        task = asyncio.current_task()
        if not self.done() and task is not None and task is _cell_task:
            yield from self._check(self).__await__()

        return (yield from super().__await__())

    __iter__ = __await__


def _warn_unretrieved(future: asyncio.Future[Any]) -> None:
    def warn() -> None:
        if getattr(future, "_log_traceback", False):
            setattr(future, "_log_traceback", False)
            method = getattr(future, "_method")
            warnings.warn(f"`{method}` failed: {future.exception()}", stacklevel=1)

    if not future.cancelled():
        future.get_loop().call_later(0.1, warn)


@dataclass
class Call:
    """A call awaiting its reply, and the views which may still send it."""

    future: asyncio.Future[Any]
    message: dict[str, Any]
    newest: bool = False
    on_error: Callable[[], None] | None = None
    views: set[str] = field(default_factory=set)

    def resolve(self, value: object) -> None:
        self._settle(self.future.set_result, value)

    def reject(self, error: Exception) -> None:
        self._settle(self.future.set_exception, error)

    def _settle(self, setter: Callable[[Any], None], value: object) -> None:
        def settle() -> None:
            if not self.future.done():
                setter(value)

        loop = self.future.get_loop()
        if loop is running_loop():
            settle()
        elif not loop.is_closed():
            loop.call_soon_threadsafe(settle)


class BrowserChannel:
    """A Pyodide kernel's end of a `BroadcastChannel`, passing each message to
    `on_message`."""

    def __init__(self, on_message: Callable[[dict[str, Any], list[Any]], None]):
        import js  # type: ignore[import-not-found]
        from pyodide.ffi import create_proxy  # type: ignore[import-not-found]

        def listener(event: Any) -> None:
            buffers = event.data.buffers.to_py()
            on_message(json.loads(event.data.content), list(buffers))

        self.name = f"perspective-{js.crypto.randomUUID()}"
        self._listener = create_proxy(listener)
        self._channel = js.BroadcastChannel.new(self.name)
        self._channel.addEventListener("message", self._listener)

    def close(self) -> None:
        self._channel.close()
        self._listener.destroy()


def open_browser_channel(
    on_message: Callable[[dict[str, Any], list[Any]], None],
) -> BrowserChannel | None:
    """The channel browser messages arrive on, when it is not the comm."""
    return BrowserChannel(on_message) if _PYODIDE else None
