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

import asyncio
import json
import logging
import re
import warnings

import polars as pl
import pytest

import perspective
from perspective.widget import (
    PerspectivePanel,
    PerspectiveViewer,
    PerspectiveWorkspace,
    _transport,
    _viewer,
    set_jupyter_html_export,
    show,
)

pytestmark = pytest.mark.filterwarnings("ignore:Deprecated in traitlets")


class FakeView:
    def __init__(self, viewer, id):
        self.viewer = viewer
        self.id = id

    def post(self, message, buffers=()):
        self.viewer._handle_custom_msg({"view": self.id, **message}, list(buffers))

    def reply(self, call, value=None, **fields):
        self.post({"type": "reply", "id": call["id"], "value": value, **fields})


class FakeBrowser:
    def __init__(self, viewer):
        self.viewer = viewer
        self.sent = []
        viewer.send = lambda message, buffers=None: self.sent.append((message, buffers))

    @property
    def calls(self):
        return [x for x, _ in self.sent if x["type"] == "call"]

    def connect(self, id="view-1"):
        view = FakeView(self.viewer, id)
        view.post({"type": "connect"})
        return view


@pytest.fixture(autouse=True)
def isolate():
    yield
    for viewer in list(_viewer._VIEWERS):
        viewer.close()

    _viewer._VIEWERS.clear()
    _viewer._DEFAULTS.clear()
    _viewer._STATIC_CALLS.clear()
    _transport._cell_task = None


@pytest.fixture
def browser():
    return FakeBrowser(PerspectiveViewer())


@pytest.fixture
def client():
    return perspective.Server().new_local_client()


@pytest.mark.asyncio
class TestCalls:
    async def test_a_call_is_queued_until_a_view_connects(self, browser):
        future = browser.viewer.restore({"group_by": ["a"]}, panel="one")
        assert browser.calls == []
        view = browser.connect()
        (call,) = browser.calls
        assert call["method"] == "restore"
        assert call["args"] == [{"group_by": ["a"]}, {"panel": "one"}]
        view.reply(call)
        assert await future is None

    async def test_queued_calls_keep_their_order_and_are_sent_once(self, browser):
        browser.viewer.flush()
        browser.viewer.reset_error()
        browser.connect("view-1")
        browser.connect("view-2")
        assert [x["method"] for x in browser.calls] == ["flush", "resetError"]

    async def test_a_binary_reply_is_bytes(self, browser):
        view = browser.connect()
        future = browser.viewer.export(method="arrow")
        (call,) = browser.calls
        view.post(
            {"type": "reply", "id": call["id"], "binary": True}, [memoryview(b"abc")]
        )
        assert await future == b"abc"

    async def test_a_rejected_call_raises_the_viewers_error(self, browser):
        view = browser.connect()
        future = browser.viewer.remove_panel("nope")
        view.reply(browser.calls[0], error="No panel `nope`")
        with pytest.raises(perspective.PerspectiveError, match="No panel `nope`"):
            await future

    async def test_the_first_of_two_views_wins(self, browser):
        one, two = browser.connect("one"), browser.connect("two")
        future = browser.viewer.get_active_panel()
        (call,) = browser.calls
        assert "view" not in call
        two.reply(call, "second")
        one.reply(call, "first")
        assert await future == "second"

    async def test_a_call_which_must_not_repeat_goes_to_the_newest_view(self, browser):
        browser.connect("one")
        two = browser.connect("two")
        browser.viewer.agent_prompt("hi")
        assert browser.calls[-1]["view"] == "two"
        two.post({"type": "closed"})
        browser.viewer.download()
        assert browser.calls[-1]["view"] == "one"

    async def test_closing_the_last_view_rejects_its_calls(self, browser):
        one, two = browser.connect("one"), browser.connect("two")
        future = browser.viewer.flush()
        one.post({"type": "closed"})
        assert not future.done()
        two.post({"type": "closed"})
        with pytest.raises(RuntimeError, match="closed"):
            await future

    async def test_closing_the_viewer_rejects_its_calls(self, browser):
        future = browser.viewer.flush()
        browser.viewer.close()
        with pytest.raises(RuntimeError, match="closed"):
            await future

        with pytest.raises(RuntimeError, match="closed"):
            browser.viewer.flush()

    async def test_only_a_failure_nobody_awaited_warns(self, browser):
        view = browser.connect()
        awaited, ignored = browser.viewer.flush(), browser.viewer.reset_error()
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            for call in browser.calls:
                view.reply(call, error="broken")

            with pytest.raises(perspective.PerspectiveError):
                await awaited

            await asyncio.sleep(0.2)

        assert [str(x.message) for x in caught] == ["`resetError` failed: broken"]
        assert ignored.done()

    async def test_the_workspace_reflects_an_awaited_call(self, browser):
        view = browser.connect()
        future = browser.viewer.restore({"title": "x"})
        workspace = {"panels": {"one": {"title": "x"}}}
        view.post({"type": "workspace", "id": "1", "value": workspace})
        view.reply(browser.calls[0])
        await future
        assert browser.viewer.workspace == workspace
        assert browser.viewer.save_workspace() == workspace

    async def test_a_views_workspace_is_sent_to_the_others(self, browser):
        one = browser.connect("one")
        browser.connect("two")
        workspace = {"panels": {"one": {"title": "x"}}}
        one.post({"type": "workspace", "id": "1", "value": workspace})
        assert [x for x, _ in browser.sent] == [
            {"type": "confirm", "view": "one", "id": "1"},
            {"type": "workspace", "view": "two", "value": workspace},
        ]

    async def test_a_message_from_another_thread_runs_on_the_viewers_loop(
        self, browser
    ):
        view = browser.connect()
        loops = []
        browser.viewer.on(
            "perspective-click", lambda _: loops.append(asyncio.get_running_loop())
        )
        future = browser.viewer.flush()
        message = {"type": "event", "event": "perspective-click", "detail": {}}
        await asyncio.to_thread(view.post, message)
        await asyncio.to_thread(view.reply, browser.calls[0])
        await future
        assert loops == [asyncio.get_running_loop()]


@pytest.mark.asyncio
class TestClients:
    async def test_loads_stack_and_eject_by_name(self, browser):
        viewer = browser.viewer
        server = perspective.Server()
        one, two = server.new_local_client(), server.new_local_client()
        viewer.load(one)
        viewer.load(two)
        viewer.load(one)
        names = [one.get_name(), two.get_name()]
        assert viewer.clients == [{"name": x, "mirror": None} for x in names]
        assert viewer.get_client(names[1]) is two
        viewer.eject(client=names[0])
        assert [x["name"] for x in viewer.clients] == names[1:]
        with pytest.raises(ValueError, match="No client named"):
            viewer.eject(client=names[0])

    async def test_loading_a_table_loads_its_client(self, browser, client):
        table = client.table({"a": [1]}, name="data")
        browser.viewer.load(client)
        browser.viewer.load(table)
        browser.connect()
        entry = {"name": client.get_name(), "mirror": None}
        assert browser.viewer.clients == [entry]
        assert [(x["method"], x["args"]) for x in browser.calls] == [
            ("load", [entry]),
            ("load_table", [entry, "data"]),
        ]

    async def test_mirrored_names_accumulate(self, browser, client):
        browser.viewer.load(client, mirror=["a"])
        browser.viewer.load(client, mirror=["b", "a"])
        assert browser.viewer.clients[0]["mirror"] == ["a", "b"]
        with pytest.raises(ValueError, match="with `mirror`"):
            browser.viewer.load(client)

    async def test_only_clients_and_tables_load(self, browser):
        for value in (perspective.Server(), {"a": [1]}):
            with pytest.raises(TypeError, match="takes a `Client` or a `Table`"):
                browser.viewer.load(value)

    async def test_metadata_comes_from_the_kernel(self, browser, client):
        client.table({"a": [1]}, name="data", metadata={"description": "Data"})
        browser.viewer.load(client)
        name = client.get_name()
        assert browser.viewer.get_table("data", client=name).size() == 1
        metadata = browser.viewer.get_table_metadata("data", client=name)
        assert metadata["description"] == "Data"
        hosted = browser.viewer.get_hosted_table_metadata(client=name)
        assert hosted["data"]["description"] == "Data"

    async def test_a_view_queries_a_loaded_client(self, browser, client):
        browser.viewer.load(client)
        name = client.get_name()
        view = browser.connect()
        requests = []
        remote = perspective.Client(requests.append, name="remote")
        loop = asyncio.get_running_loop()
        names = loop.run_in_executor(None, remote.get_hosted_table_names)
        client.table({"a": [1]}, name="data")
        answered = 0
        while not names.done():
            while requests:
                view.post({"type": "data", "client": name}, [requests.pop(0)])

            data = [x for x in browser.sent if x[0]["type"] == "data"]
            for message, (response,) in data[answered:]:
                assert (message["view"], message["client"]) == ("view-1", name)
                await asyncio.to_thread(remote.handle_response, bytes(response))

            answered = len(data)
            await asyncio.sleep(0.01)

        assert await names == ["data"]
        view.post({"type": "hangup", "client": name})
        assert browser.viewer._views["view-1"].sessions == {}

    async def test_a_batch_is_confirmed_then_received_in_order(self, browser):
        view = browser.connect()
        first = browser.viewer.flush()
        second = browser.viewer.flush()
        a, b = browser.calls
        view.post(
            {
                "type": "batch",
                "id": "batch-1",
                "messages": [
                    {"type": "unknown-client", "buffers": 0},
                    {"type": "reply", "id": b["id"], "binary": True, "buffers": 1},
                    {"type": "data", "client": "missing", "buffers": 1},
                    {"type": "reply", "id": a["id"], "value": {}, "buffers": 0},
                ],
            },
            [b"<html>", b"request"],
        )

        receipt = {"type": "received", "view": "view-1", "id": "batch-1"}
        assert browser.sent[-1] == (receipt, None)
        assert await first == {}
        assert await second == b"<html>"


def test_a_viewer_takes_no_arguments():
    with pytest.raises(TypeError):
        PerspectiveViewer({"a": [1]})

    with pytest.raises(TypeError):
        PerspectiveViewer(workspace={})


@pytest.mark.asyncio
class TestPanel:
    async def test_data_is_hosted_and_shown_with_the_config(self):
        viewer = PerspectivePanel(
            pl.DataFrame({"a": [1, 2]}), plugin="Y Bar", group_by=["a"]
        )
        browser = FakeBrowser(viewer)
        browser.connect()
        load, restore = browser.calls
        assert (load["method"], restore["method"]) == ("load", "restore")
        config = dict(restore["args"][0])
        table = viewer.get_table(config.pop("table"), client=load["args"][0]["name"])
        assert table.view().to_columns() == {"a": [1, 2]}
        assert config == {"plugin": "Y Bar", "group_by": ["a"]}

    async def test_table_names_a_table_of_a_client(self, client):
        client.table({"a": [1]}, name="orders")
        browser = FakeBrowser(PerspectivePanel(client, table="orders", title="A"))
        browser.connect()
        assert [x["method"] for x in browser.calls] == ["load", "restore"]
        assert browser.calls[-1]["args"][0] == {"table": "orders", "title": "A"}

    async def test_the_first_table_is_shown_from_its_own_client(self, client):
        table = client.table({"a": [1]}, name="orders")
        other = perspective.Server().new_local_client()
        viewer = PerspectivePanel(other, table, client)
        browser = FakeBrowser(viewer)
        browser.connect()
        assert [x["method"] for x in browser.calls] == ["load", "load", "restore"]
        names = [x["name"] for x in viewer.clients]
        assert names == [other.get_name(), client.get_name()]
        config = {"table": "orders", "client": client.get_name()}
        assert browser.calls[-1]["args"][0] == config

    async def test_a_panel_needs_a_table(self, client):
        with pytest.raises(TypeError, match="source"):
            PerspectivePanel(table="orders")

        with pytest.raises(ValueError, match="needs a `table`"):
            PerspectivePanel(client, group_by=["a"])

        assert all(x._closed for x in _viewer._VIEWERS)

    async def test_a_source_which_cannot_load_closes_the_viewer(self):
        with pytest.raises(TypeError, match="new_local_client"):
            PerspectivePanel(perspective.Server())

        with pytest.raises(TypeError, match="Unknown input type"):
            PerspectivePanel(True)

        assert all(x._closed for x in _viewer._VIEWERS)


@pytest.mark.asyncio
class TestShow:
    async def test_the_config_selects_the_constructor(self, client):
        table = client.table({"a": [1]}, name="orders")
        assert isinstance(show(client, table="orders"), PerspectivePanel)
        assert isinstance(
            show(table, group_by=["a"], theme="Pro Dark"), PerspectivePanel
        )
        layout = {"type": "tab-layout", "tabs": ["one"]}
        config = {"panels": {"one": {"table": "orders"}}, "layout": layout}
        viewer = show(table, **config)
        assert isinstance(viewer, PerspectiveWorkspace)
        assert viewer.workspace == config
        assert isinstance(show(client, **viewer.save_workspace()), PerspectiveWorkspace)

    async def test_the_sources_select_the_constructor_otherwise(self, client):
        table = client.table({"a": [1]}, name="orders")
        assert isinstance(show({"a": [1]}), PerspectivePanel)
        assert isinstance(show(client, table, theme="Pro Dark"), PerspectivePanel)
        assert isinstance(show(client, theme="Pro Dark"), PerspectiveWorkspace)
        assert isinstance(show(), PerspectiveWorkspace)

    async def test_panel_and_workspace_options_do_not_mix(self, client):
        with pytest.raises(TypeError, match=r"\(group_by\).*\(layout\)"):
            show(client, group_by=["a"], layout={})

    async def test_a_panel_still_needs_a_table(self, client):
        with pytest.raises(ValueError, match="needs a `table`"):
            show(client, group_by=["a"])

        with pytest.raises(TypeError, match="source"):
            show(table="orders")

    async def test_an_unknown_option_is_passed_to_a_panel(self, client):
        with pytest.raises(ValueError, match="needs a `table`"):
            show(client, group_bye=["a"])


@pytest.mark.asyncio
class TestWorkspace:
    async def test_the_config_is_the_initial_workspace(self, client):
        table = client.table({"a": [1]}, name="orders")
        config = {
            "panels": {"one": {"table": "orders"}},
            "layout": {"type": "tab-layout", "tabs": ["one"]},
        }
        viewer = PerspectiveWorkspace(table, **config)
        browser = FakeBrowser(viewer)
        browser.connect()
        assert [x["method"] for x in browser.calls] == ["load"]
        assert viewer.workspace == config
        again = PerspectiveWorkspace(client, **viewer.save_workspace())
        assert again.workspace == config

    async def test_no_panel_is_shown_without_a_layout(self, client):
        table = client.table({"a": [1]}, name="orders")
        viewer = PerspectiveWorkspace(client, table, {"b": [1]}, theme="Pro Dark")
        browser = FakeBrowser(viewer)
        browser.connect()
        assert [x["method"] for x in browser.calls] == ["load", "load"]
        assert viewer.workspace == {"layout": {}, "theme": "Pro Dark"}

    async def test_a_client_can_be_loaded_later(self, client):
        client.table({"a": [1]}, name="orders")
        layout = {"type": "tab-layout", "tabs": ["one"]}
        panels = {"one": {"table": "orders"}}
        viewer = PerspectiveWorkspace(panels=panels, layout=layout)
        assert viewer.clients == []
        viewer.load(client, mirror=["orders"])
        assert viewer.workspace == {"layout": layout, "panels": panels}

    async def test_a_source_which_cannot_load_closes_the_viewer(self):
        with pytest.raises(TypeError, match="Unknown input type"):
            PerspectiveWorkspace(True)

        assert all(x._closed for x in _viewer._VIEWERS)


@pytest.mark.asyncio
class TestDefaults:
    async def test_defaults_reach_every_viewer(self):
        before = PerspectiveViewer()
        future = PerspectiveViewer.set_plugin_config_defaults(
            {"a": 1}, plugin="Datagrid"
        )
        after = PerspectiveViewer()
        (entry,) = before.config_defaults
        assert after.config_defaults == [entry]
        assert entry["args"] == [{"a": 1}, {"plugin": "Datagrid"}]
        browser = FakeBrowser(after)
        view = browser.connect()
        (call,) = browser.calls
        assert (call["target"], call["args"]) == ("defaults", [entry])
        view.reply(call)
        assert await future is None

    async def test_a_rejected_default_is_dropped(self, browser):
        view = browser.connect()
        future = PerspectiveViewer.set_column_config_defaults({"a": 1}, plugin="nope")
        view.reply(browser.calls[0], error="Unknown plugin")
        with pytest.raises(perspective.PerspectiveError):
            await future

        assert browser.viewer.config_defaults == []

    async def test_defaults_are_read_from_the_element_class(self, browser):
        view = browser.connect()
        future = PerspectiveViewer.get_plugin_config_defaults()
        (call,) = browser.calls
        assert (call["target"], call["method"]) == ("class", "getPluginConfigDefaults")
        view.reply(call, [{"defaults": {"a": 1}}])
        assert await future == [{"defaults": {"a": 1}}]


@pytest.mark.asyncio
class TestEvents:
    async def test_callbacks_receive_the_detail(self, browser):
        view = browser.connect()
        received = []

        async def on_select(detail):
            await asyncio.sleep(0)
            received.append(detail)

        browser.viewer.on("perspective-select", on_select)
        browser.viewer.on("perspective-select", received.append)
        view.post(
            {"type": "event", "event": "perspective-select", "detail": {"rows": 1}}
        )
        await asyncio.sleep(0.01)
        assert received == [{"rows": 1}, {"rows": 1}]

    async def test_a_failing_callback_does_not_stop_the_others(self, browser, caplog):
        view = browser.connect()
        received = []
        browser.viewer.on("perspective-workspace-update", lambda _: 1 / 0)
        browser.viewer.on("perspective-workspace-update", received.append)
        with caplog.at_level(logging.ERROR):
            view.post(
                {
                    "type": "event",
                    "event": "perspective-workspace-update",
                    "detail": None,
                }
            )

        assert received == [None]
        assert "ZeroDivisionError" in caplog.text

    async def test_an_unknown_event_raises(self, browser):
        with pytest.raises(ValueError, match="perspective-click"):
            browser.viewer.on("click", print)


@pytest.mark.asyncio
class TestGuard:
    @pytest.fixture(autouse=True)
    def cell(self, monkeypatch):
        self.monkeypatch = monkeypatch
        self.kernel(7, 4)

    def kernel(self, *version):
        self.monkeypatch.setattr(_transport, "_kernel_version", lambda: version)

    def enter_cell(self):
        _transport._track_cell()

    async def test_an_undisplayed_viewer_raises(self, browser):
        self.enter_cell()
        with pytest.raises(RuntimeError, match="display"):
            await browser.viewer.flush()

    async def test_a_displayed_viewer_waits_for_its_view(self, browser):
        self.enter_cell()
        browser.viewer._repr_mimebundle_()
        loop = asyncio.get_running_loop()
        future = browser.viewer.get_active_panel()
        loop.call_later(0.01, browser.connect)
        loop.call_later(
            0.02,
            lambda: FakeView(browser.viewer, "view-1").reply(browser.calls[0], "one"),
        )
        assert await future == "one"

    async def test_a_view_which_never_connects_raises(self, browser):
        self.enter_cell()
        self.monkeypatch.setattr(_transport, "CONNECT_TIMEOUT", 0.01)
        browser.viewer._repr_mimebundle_()
        with pytest.raises(RuntimeError, match="No view connected"):
            await browser.viewer.flush()

    async def test_a_blocked_kernel_raises_and_the_future_survives(self, browser):
        self.kernel(6, 31)
        view = browser.connect()
        self.enter_cell()
        future = browser.viewer.get_active_panel()
        with pytest.raises(RuntimeError, match="later cell"):
            await future

        view.reply(browser.calls[0], "one")
        assert await future == "one"

    async def test_a_subshell_view_is_awaited(self, browser):
        self.kernel(7, 2)
        self.enter_cell()
        view = await asyncio.to_thread(browser.connect)
        future = browser.viewer.get_active_panel()
        asyncio.get_running_loop().call_later(
            0.01, lambda: view.reply(browser.calls[0], "one")
        )
        assert await future == "one"

    async def test_a_view_behind_the_cell_raises(self, browser):
        self.kernel(7, 2)
        self.enter_cell()
        browser.connect()
        with pytest.raises(RuntimeError, match="later cell"):
            await browser.viewer.flush()

    async def test_other_tasks_wait(self, browser):
        self.kernel(6, 31)
        self.enter_cell()
        future = browser.viewer.get_active_panel()

        async def callback():
            return await future

        task = asyncio.create_task(callback())
        await asyncio.sleep(0)
        view = browser.connect()
        view.reply(browser.calls[0], "one")
        assert await task == "one"


@pytest.mark.asyncio
class TestHtmlExport:
    @pytest.fixture(autouse=True)
    def enable(self):
        set_jupyter_html_export(True)
        yield
        set_jupyter_html_export(False)

    def state(self, viewer):
        data, _ = viewer._repr_mimebundle_()
        assert "application/vnd.jupyter.widget-view+json" in data
        (state,) = re.findall(
            r'<script type="application/json">(.*?)</script>', data["text/html"], re.S
        )
        return json.loads(state)

    async def test_embeds_only_the_tables_which_are_shown(self, client):
        for name in ("one", "two", "three", "</script>"):
            client.table({"a": [1]}, name=name, index="a")

        viewer = PerspectiveWorkspace(
            panels={"p": {"table": "one"}, "q": {"table": "derived"}},
            derived_tables={"derived": {"table": "</script>"}},
            layout={"type": "tab-layout", "tabs": ["p", "q"]},
        )
        viewer.load(client)
        viewer.restore({"table": {"table": "two", "group_by": ["a"]}})
        viewer.agent_config({"api_key": "secret"})
        state = self.state(viewer)
        assert {x["name"] for x in state["tables"]} == {"one", "two", "</script>"}
        assert {x["index"] for x in state["tables"]} == {"a"}
        assert [x["method"] for x in state["calls"]] == ["restore"]
        assert "secret" not in json.dumps(state)

    async def test_a_missing_table_warns(self, client):
        viewer = PerspectiveWorkspace(
            panels={"p": {"table": "gone"}},
            layout={"type": "tab-layout", "tabs": ["p"]},
        )
        viewer.load(client)
        with pytest.warns(UserWarning, match="omits `gone`"):
            assert self.state(viewer)["tables"] == []


def test_the_global_client_functions_are_its_methods():
    perspective.table({"a": [1, 2]}, name="global_client_table")
    assert perspective.open_table("global_client_table").size() == 2
