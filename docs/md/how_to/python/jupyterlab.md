# `PerspectiveViewer` for notebooks

`PerspectiveViewer` is the `<perspective-viewer>` Custom Element as a notebook
widget. Its methods are the element's own, in snake case, and take the same
configs.

## Installation

`PerspectiveViewer` is an [AnyWidget](https://anywidget.dev), shipped as a
prebuilt bundle inside the `perspective-python` wheel. There is no separate
labextension to install or version-match — install the `jupyter` extra, which
adds the `anywidget` dependency:

```bash
pip install "perspective-python[jupyter]"
```

The same wheel works in JupyterLab, classic Jupyter Notebook, VSCode notebooks,
Google Colab and Marimo.

<div class="warning">The <code>@perspective-dev/jupyterlab</code> package is
now <em>optional</em> and no longer ships the widget. It provides only the
"Open With &rarr; Perspective" file renderers for <code>csv</code>,
<code>json</code> and <code>arrow</code> files in JupyterLab.</div>

## Usage

Pass a viewer your data, in any format `Client.table()` accepts, such as a
Polars or Pandas `DataFrame`:

```python
from perspective.widget import PerspectiveViewer

PerspectiveViewer(df)
```

Data passed this way is copied into a new `Table`, hosted for that viewer alone.
The constructor also takes a `Client` or a `Table` you already have, which it
passes to `load()`, and any number of these can be given. The first table is
shown, unless a `workspace` says which panels to show. A `workspace` refers to
tables by name, so name the ones it uses:

```python
import perspective

client = perspective.Server().new_local_client()
client.table(orders_df, name="orders")
client.table(trades_df, name="trades")

PerspectiveViewer(
    client,
    workspace={
        "panels": {
            "one": {"table": "orders", "plugin": "X Bar", "group_by": ["Region"]},
            "two": {"table": "trades"},
        },
    },
)
```

To update or share a table, host it yourself, load the `Client` which hosts it,
and restore a config which names it:

```python
import perspective
from perspective.widget import PerspectiveViewer

client = perspective.Server().new_local_client()
table = client.table(data, name="orders")

viewer = PerspectiveViewer()
viewer.load(client)
viewer.restore({
    "table": "orders",
    "plugin": "X Bar",
    "group_by": ["Region"],
    "columns": ["Sales"],
})
viewer
```

`load()` makes every table the client hosts available, including those created
later, and can be called again to add more clients. `eject(client=...)` removes
one by name. Updates to a table, such as `table.update(rows)`, are shown as they
happen.

`load(table)` is a shortcut which loads the table's client and shows the table.

## Panels

A viewer shows one or more panels. `restore()` updates the active panel, or the
one named by `panel`:

```python
viewer.add_panel({"table": "orders", "plugin": "Datagrid"})
viewer.restore({"filter": [["Sales", ">", 100]]}, panel="orders")
```

## Replies

Every method which runs in the browser sends its call immediately and returns a
future. Ignore it, or `await` it for the reply:

```python
await viewer.restore({"group_by": ["State"]})
csv = await viewer.export(method="csv")
```

A call the viewer rejects raises a `PerspectiveError` when awaited, and warns
otherwise. Calls made before the viewer is displayed are sent once it is.

A cell can await its own calls when the kernel receives browser messages while a
cell runs, which needs one of:

- `ipykernel` 7.4 or later
- `ipykernel` 7 with JupyterLab 4.4.4 or later
- JupyterLite with the Pyodide kernel

Elsewhere, awaiting in the same cell raises a `RuntimeError` rather than
blocking the notebook. Keep the future, and await it in a later cell:

```python
future = viewer.export(method="csv")
```

```python
csv = await future
```

`export()` returns what the viewer shows. To query the data without a browser,
use a `View`, e.g. `table.view(group_by=["State"]).to_csv()`.

## Saving and restoring

`viewer.workspace` is the viewer's state as last saved by the browser, including
changes made in the UI, and is stored in the notebook. `save_workspace()`
returns a copy, which a new viewer can start from:

```python
saved = viewer.save_workspace()
```

```python
viewer = PerspectiveViewer(workspace=saved)
viewer.load(client)
viewer
```

## Events

`on()` calls a function, or a coroutine function, with the detail of each event
the element dispatches: `perspective-click`, `perspective-select`,
`perspective-global-filter` and `perspective-workspace-update`.

```python
viewer.on("perspective-click", lambda detail: print(detail))
```

## Replicating tables in the browser

By default tables are queried in the Python kernel, and the browser receives
only the rows it shows. Name tables in `mirror` to replicate them in the
browser, which then queries its own copy and follows updates to the original:

```python
viewer.load(client, mirror=["orders"])
```

Only the tables in `mirror` are available from that client.

## Config defaults

`set_plugin_config_defaults()` and `set_column_config_defaults()` set defaults
for every viewer in the kernel:

```python
PerspectiveViewer.set_plugin_config_defaults(
    {"edit_mode": "EDIT"},
    plugin="Datagrid",
)
```

## Exporting a notebook to HTML

Call `set_jupyter_html_export(True)`, or set the environment variable
`PSP_JUPYTER_HTML_EXPORT=1`, before displaying a viewer to include an
interactive copy in the notebook's HTML export. The page embeds every table the
viewer shows.

```python
from perspective.widget import set_jupyter_html_export

set_jupyter_html_export(True)
```

## `PerspectiveRenderer`

The optional `@perspective-dev/jupyterlab` package exposes a JS-only
`mimerender-extension`. This lets you view `csv`, `json`, and `arrow` files
directly from the JupyterLab file browser — right-click one of these files and
choose `Open With → Perspective`.

```bash
jupyter labextension install @perspective-dev/jupyterlab
```

This package is independent of `PerspectiveViewer`; install it only if you want
the file renderers.
