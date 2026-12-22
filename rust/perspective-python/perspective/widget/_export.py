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

import base64
import json
import os
import pathlib
import warnings
from collections.abc import Iterator, Mapping
from string import Template
from typing import Any

from perspective import Client, __version__

_TEMPLATE = (
    pathlib.Path(__file__).parent.parent
    / "templates"
    / "exported_widget.html.template"
)

_REPLAYED = (
    "addPanel",
    "removePanel",
    "restore",
    "restoreWorkspace",
    "setActivePanel",
)


def enabled() -> bool:
    """Whether viewers include an HTML export of themselves in their output."""
    return os.environ.get("PSP_JUPYTER_HTML_EXPORT", None) == "1"


def set_jupyter_html_export(val: bool) -> None:
    """Enables HTML export for Jupyter widgets, when set to True.
    HTML export can also be enabled by setting the environment variable
    `PSP_JUPYTER_HTML_EXPORT` to the string `1`.
    """
    os.environ["PSP_JUPYTER_HTML_EXPORT"] = "1" if val else "0"


def _config_tables(config: Mapping[str, Any]) -> Iterator[tuple[str | None, str]]:
    table = config.get("table")
    if isinstance(table, Mapping):
        yield from _config_tables(table)
    elif table is not None:
        yield config.get("client"), table


def _workspace_tables(
    workspace: Mapping[str, Any],
) -> Iterator[tuple[str | None, str]]:
    derived = workspace.get("derived_tables") or {}
    panels = workspace.get("panels") or {}
    for config in (*derived.values(), *panels.values()):
        for client, table in _config_tables(config):
            if table not in derived:
                yield client, table


def _call_tables(call: Mapping[str, Any]) -> Iterator[tuple[str | None, str]]:
    if call["method"] == "load_table":
        entry, table = call["args"]
        yield entry["name"], table
    elif call["method"] == "restoreWorkspace":
        yield from _workspace_tables(call["args"][0])
    elif call["method"] in ("restore", "addPanel"):
        yield from _config_tables(call["args"][0])


def _is_replayed(call: Mapping[str, Any]) -> bool:
    if call.get("target") == "clients":
        return call["method"] == "load_table"

    return call.get("target") is None and call["method"] in _REPLAYED


def _host(
    clients: Mapping[str, Any], client: str | None, table: str
) -> tuple[str, Any] | None:
    for name, source in clients.items():
        if client in (None, name) and isinstance(source, Client):
            if table in source.get_hosted_table_names():
                return name, source.open_table(table)

    warnings.warn(f"The HTML export omits `{table}`, which no loaded `Client` hosts.")
    return None


def _embed(name: str, table: Any) -> dict[str, Any]:
    view = table.view()
    try:
        data = base64.b64encode(view.to_arrow()).decode("ascii")
    finally:
        view.delete()

    return {
        "client": name,
        "name": table.get_name(),
        "index": table.get_index(),
        "data": data,
    }


def _cdn(module: str, path: str) -> str:
    return f"https://cdn.jsdelivr.net/npm/@perspective-dev/{module}@{__version__}/dist/{path}"


def render(
    viewer_id: str,
    clients: Mapping[str, Any],
    defaults: list[dict[str, Any]],
    workspace: Mapping[str, Any],
    queued: list[dict[str, Any]],
) -> str:
    """A page showing `workspace` and then the effect of `queued` calls, with the
    data of every table they name."""
    calls = [x for x in queued if _is_replayed(x)]
    references = [*_workspace_tables(workspace)]
    for call in calls:
        references.extend(_call_tables(call))

    tables = {}
    for client, table in dict.fromkeys(references):
        host = _host(clients, client, table)
        if host is not None and (host[0], table) not in tables:
            tables[host[0], table] = _embed(*host)

    state = {
        "clients": list(clients),
        "tables": list(tables.values()),
        "defaults": defaults,
        "workspace": workspace,
        "calls": [{"method": x["method"], "args": x["args"]} for x in calls],
    }

    return Template(_TEMPLATE.read_text(encoding="utf-8")).substitute(
        psp_cdn_perspective=_cdn("client", "cdn/perspective.js"),
        psp_cdn_perspective_viewer=_cdn("viewer", "cdn/perspective-viewer.js"),
        psp_cdn_perspective_viewer_datagrid=_cdn(
            "viewer-datagrid", "cdn/perspective-viewer-datagrid.js"
        ),
        psp_cdn_perspective_viewer_charts=_cdn(
            "viewer-charts", "cdn/perspective-viewer-charts.js"
        ),
        psp_cdn_perspective_viewer_themes=_cdn("viewer", "css/themes.css"),
        viewer_id=viewer_id,
        state=json.dumps(state).replace("<", "\\u003c"),
    )
