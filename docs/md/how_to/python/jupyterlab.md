# Perspective in notebooks

`perspective.widget` shows data in a notebook as an interactive data grid, pivot
table and chart. Call `show()` with a `DataFrame` to start:

```python
from perspective.widget import show

show(df)
```

## Installation

The widget is an [AnyWidget](https://anywidget.dev), shipped as a prebuilt
bundle inside the `perspective-python` wheel. There is no separate labextension
to install or version-match — install the `jupyter` extra, which adds the
`anywidget` dependency:

```bash
pip install "perspective-python[jupyter]"
```

The same wheel works in JupyterLab, classic Jupyter Notebook, VSCode notebooks,
Google Colab and Marimo.

<div class="warning">The <code>@perspective-dev/jupyterlab</code> package is
now <em>optional</em> and no longer ships the widget. It provides only the
"Open With &rarr; Perspective" file renderers for <code>csv</code>,
<code>json</code> and <code>arrow</code> files in JupyterLab.</div>

## `show()`

Pass `show()` your data, in any format `Client.table()` accepts, such as a
Polars or Pandas `DataFrame`, and any
[view](../../explanation/view/config/grouping_and_pivots.md) or plugin option as
a keyword:

```python
show(df, plugin="X Bar", group_by=["Region"], columns=["Sales"])
```

Data passed this way is copied into a new `Table` for that widget alone. To name
a table, update it later or show it more than once, create it yourself and pass
its `Client`:

```python
import perspective

client = perspective.Server().new_local_client()
orders = client.table(orders_df, name="orders")
trades = client.table(trades_df, name="trades")

show(client, table="orders", plugin="X Bar", group_by=["Region"])
```

Updates to the table are shown as they happen:

```python
orders.update(new_rows)
```

`show()` creates a [`PerspectiveWorkspace`](#perspectiveworkspace) when given
workspace options such as `panels` and `layout`, and a
[`PerspectivePanel`](#perspectivepanel) when given panel options such as `table`
and `group_by`. Mixing the two raises a `TypeError`. Without either, a `Table`
or data is shown in a panel, and a `Client` alone starts an empty workspace.

The widget is returned rather than displayed, so make `show()` the last line of
a cell, or pass its result to `display()`.

## `PerspectiveWorkspace`

A `PerspectiveWorkspace` shows several panels. `panels` configures each one, and
`layout` arranges them by name:

```python
from perspective.widget import PerspectiveWorkspace

workspace = PerspectiveWorkspace(
    client,
    panels={
        "chart": {"table": "orders", "plugin": "X Bar", "group_by": ["Region"]},
        "grid": {"table": "trades"},
    },
    layout={
        "type": "split-layout",
        "orientation": "horizontal",
        "sizes": [0.5, 0.5],
        "children": [
            {"type": "tab-layout", "tabs": ["chart"]},
            {"type": "tab-layout", "tabs": ["grid"]},
        ],
    },
)

workspace
```

Only the panels which `layout` places are shown, so a workspace without a
`layout` starts empty. See [Arranging panels](../javascript/layout.md) for what
a layout can contain.

### Saving and restoring

`save_workspace()` returns the current workspace, including changes made in the
UI. Call it from a later cell:

```python
saved = workspace.save_workspace()
```

Pass the result as options to recreate it:

```python
PerspectiveWorkspace(client, **saved)
```

## `PerspectivePanel`

A `PerspectivePanel` starts with one panel, configured by its keywords:

```python
from perspective.widget import PerspectivePanel

PerspectivePanel(df, plugin="X Bar", group_by=["Region"], columns=["Sales"])
```

It takes the same sources as a `PerspectiveWorkspace`, but needs at least one,
and shows the first `Table` or data among them. Use `table` to choose another by
name, which is required when every source is a `Client`:

```python
PerspectivePanel(client, table="orders", plugin="X Bar")
```

More panels can be added from the UI, and `save_workspace()` saves them all.

## Exporting a notebook to HTML

Call `set_jupyter_html_export(True)`, or set the environment variable
`PSP_JUPYTER_HTML_EXPORT=1`, before displaying a widget to include an
interactive copy in the notebook's HTML export. The page embeds every table the
widget shows.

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

This package is independent of the widget; install it only if you want the file
renderers.
