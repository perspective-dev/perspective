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
from perspective.widget import PerspectiveViewer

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
    viewer = PerspectiveViewer(workspace=workspace)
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


def sources(client: Client, table: Table) -> PerspectiveViewer:
    return PerspectiveViewer(client, table, {"a": [1]}, workspace=workspace)


def unknown_option() -> None:
    PerspectiveViewer({"a": [1]}, plugin="Y Bar")  # pyright: ignore[reportCallIssue]


def saved(viewer: PerspectiveViewer) -> PerspectiveViewer:
    return PerspectiveViewer(workspace=viewer.save_workspace())


def invalid_workspace() -> None:
    PerspectiveViewer(workspace={"panels": []})  # pyright: ignore[reportArgumentType]


def invalid_config(viewer: PerspectiveViewer) -> None:
    viewer.restore({"group_by": "State"})  # pyright: ignore[reportArgumentType]


async def wrong_reply(viewer: PerspectiveViewer) -> int:
    return await viewer.add_panel({"table": "a"})  # pyright: ignore[reportReturnType]


def not_awaited(viewer: PerspectiveViewer) -> str:
    return viewer.add_panel({"table": "a"})  # pyright: ignore[reportReturnType]
