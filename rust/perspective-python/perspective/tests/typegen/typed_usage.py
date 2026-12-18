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

from perspective.types import (
    ViewConfigUpdate,
    ViewerConfigUpdate,
    WorkspaceConfigUpdate,
)
from perspective.widget import PerspectiveWidget, PerspectiveWidgetOptions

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

options: PerspectiveWidgetOptions = {
    "plugin": "Datagrid",
    "theme": None,
    "filter": [["Sales", ">", 100]],
}

unknown_key: ViewerConfigUpdate = {"group_bye": []}  # pyright: ignore[reportAssignmentType]

wrong_value: ViewerConfigUpdate = {"group_by": "State"}  # pyright: ignore[reportAssignmentType]

wrong_literal: ViewerConfigUpdate = {"group_rollup_mode": "sideways"}  # pyright: ignore[reportAssignmentType]


def widget(data: dict[str, list[int]]) -> PerspectiveWidget:
    return PerspectiveWidget(data, group_by=["a"], sort=[["a", "desc"]])


def widget_from_options(data: dict[str, list[int]]) -> PerspectiveWidget:
    return PerspectiveWidget(data, **options)


def unknown_keyword(data: dict[str, list[int]]) -> PerspectiveWidget:
    return PerspectiveWidget(data, group_bye=["a"])  # pyright: ignore[reportCallIssue]
