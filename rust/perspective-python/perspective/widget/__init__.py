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

from ._export import set_jupyter_html_export
from ._viewer import PerspectiveViewer, ViewerEvent

__all__ = ["PerspectiveViewer", "ViewerEvent", "set_jupyter_html_export"]

__doc__ = """
`PerspectiveViewer` is `<perspective-viewer>` as a notebook widget, for
JupyterLab, JupyterLite and any other [`anywidget`](https://anywidget.dev) host.
Its methods are the element's own, in snake case.

Pass it data to show it:

```python
from perspective.widget import PerspectiveViewer

PerspectiveViewer(df)
```

Load a `Client` to make the tables it hosts available, then show one:

```python
import perspective
from perspective.widget import PerspectiveViewer

client = perspective.Server().new_local_client()
client.table(data, name="orders")

viewer = PerspectiveViewer()
viewer.load(client)
viewer.restore({"table": "orders", "plugin": "X Bar", "group_by": ["Region"]})
viewer
```

## Calls

A method which runs in the browser sends its call immediately and returns a
future, which can be ignored. Awaiting it returns the element's reply, or raises
its error:

```python
csv = await viewer.export(method="csv")
await viewer.restore({"filter": [["Sales", ">", 100]]})
viewer.workspace["panels"]
```

Awaiting a call in the cell which made it needs a kernel which receives browser
messages while a cell runs: JupyterLite, `ipykernel` 7.4 or later, or `ipykernel`
7 with JupyterLab 4.4.4 or later. Elsewhere it raises a `RuntimeError`, and the
future can be awaited in a later cell.

## State

`viewer.workspace` is the workspace as the browser last saved it, up to date
after any awaited call, and `viewer.save_workspace()` copies it. It is stored in
the notebook. `viewer.on(event, callback)` calls back for the element's events.

## Replicas

`viewer.load(client, mirror=["orders"])` replicates the named tables in the
browser, which queries them there rather than in the kernel, and follows their
updates.
"""
