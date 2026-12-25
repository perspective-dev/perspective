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

from perspective import Client, Server, Table
from perspective.types import (
    ViewConfigUpdate,
    ViewerConfigUpdate,
    WorkspaceConfigUpdate,
)
from perspective.widget import (
    PerspectivePanel,
    PerspectiveViewer,
    PerspectiveWorkspace,
    show,
)

restore: ViewerConfigUpdate = {
    "plugin": "Y Bar",
    "group_by": ["State"],
    "filter": [["Sales", ">", 100]],
    "sort": [("Sales", "desc")],
    "columns": None,
}

reset: ViewerConfigUpdate = {"filter": None, "plugin_config": None}

view: ViewConfigUpdate = {"aggregates": {"Sales": "avg"}, "group_by_depth": 1}

workspace: WorkspaceConfigUpdate = {
    "layout": None,
    "panels": {"one": {"table": "superstore", "group_by": ["Region"]}},
}

unknown_key: ViewerConfigUpdate = {"group_bye": []}  # pyright: ignore[reportAssignmentType]

wrong_value: ViewerConfigUpdate = {"group_by": "State"}  # pyright: ignore[reportAssignmentType]

wrong_literal: ViewerConfigUpdate = {"group_rollup_mode": "sideways"}  # pyright: ignore[reportAssignmentType]



async def viewer(client: Client, table: Table) -> str | bytes | None:
    viewer = PerspectiveViewer()
    viewer.load(client, mirror=["superstore"])
    viewer.load(table)
    viewer.restore(restore, panel="one")
    await viewer.restore_workspace(viewer.save_workspace())
    active: str | None = await viewer.get_active_panel()
    viewer.set_active_panel(active or await viewer.add_panel({"table": "orders"}))
    exported = await viewer.export(method="csv")
    return None if isinstance(exported, dict) else exported


def table(client: Client) -> Table:
    return client.table({"a": [1]}, name="a", index=["a"])


def load_server(viewer: PerspectiveViewer, server: Server) -> None:
    viewer.load(server)  # pyright: ignore[reportArgumentType]


def no_arguments() -> None:
    PerspectiveViewer({"a": [1]})  # pyright: ignore[reportCallIssue]


def panel(client: Client, table: Table) -> PerspectiveViewer:
    PerspectivePanel({"a": [1]}, plugin="Y Bar", group_by=["a"])
    PerspectivePanel(client, table, **restore)
    return PerspectivePanel(client, table="orders")


def saved_panel(client: Client, viewer: PerspectiveViewer) -> PerspectiveViewer:
    return PerspectivePanel(client, **viewer.save_workspace()["panels"]["one"])


def panel_without_source() -> None:
    PerspectivePanel(table="orders")  # pyright: ignore[reportCallIssue]


def panel_unknown_option() -> None:
    PerspectivePanel({"a": [1]}, group_bye=[])  # pyright: ignore[reportCallIssue]


def panel_invalid_option() -> None:
    PerspectivePanel({"a": [1]}, group_by=1)  # pyright: ignore[reportArgumentType]


def sources(client: Client, table: Table) -> PerspectiveViewer:
    PerspectiveWorkspace(client, layout={"type": "tab-layout", "tabs": ["one"]})
    return PerspectiveWorkspace(client, table, {"a": [1]}, **workspace)


def saved(client: Client, viewer: PerspectiveViewer) -> PerspectiveViewer:
    return PerspectiveWorkspace(client, **viewer.save_workspace())


def invalid_workspace() -> None:
    PerspectiveWorkspace(panels=[])  # pyright: ignore[reportArgumentType]


def shown(client: Client, table: Table, viewer: PerspectiveViewer) -> PerspectiveViewer:
    show({"a": [1]}, plugin="Y Bar", group_by=["a"])
    show(client, table="orders")
    show(client, table, **restore)
    show(client, **workspace)
    show(client)
    return show(client, **viewer.save_workspace())


def shown_mixed(client: Client) -> None:
    show(client, group_by=["a"], layout={})  # pyright: ignore[reportCallIssue]


def shown_unknown_option() -> None:
    show({"a": [1]}, group_bye=[])  # pyright: ignore[reportCallIssue]


def invalid_config(viewer: PerspectiveViewer) -> None:
    viewer.restore({"group_by": "State"})  # pyright: ignore[reportArgumentType]


async def wrong_reply(viewer: PerspectiveViewer) -> int:
    return await viewer.add_panel({"table": "a"})  # pyright: ignore[reportReturnType]


def not_awaited(viewer: PerspectiveViewer) -> str:
    return viewer.add_panel({"table": "a"})  # pyright: ignore[reportReturnType]
