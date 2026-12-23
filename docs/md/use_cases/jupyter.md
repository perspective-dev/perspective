# Interactive pivot tables and charts in Jupyter

<!-- description: PerspectiveViewer is an interactive data grid, pivot table and charting widget for JupyterLab, Jupyter Notebook, VS Code, Colab and marimo. Load a pandas, polars or pyarrow DataFrame and explore millions of rows without writing plotting code. -->

`PerspectiveViewer` puts the full `<perspective-viewer>` UI in a notebook cell.
Load a DataFrame and you get a sortable, filterable data grid; drag a column to
_Group By_ and it becomes a pivot table; pick a chart type and it becomes a bar,
line, scatter, heatmap, treemap or map — all without writing plotting code or
re-running the cell.

```bash
pip install "perspective-python[jupyter]"
```

```python
import pandas as pd
from perspective.widget import PerspectivePanel

df = pd.read_parquet("trips.parquet")
viewer = PerspectivePanel(df)
viewer
```

It is built on [anywidget](https://anywidget.dev/), so the same wheel works in
JupyterLab, classic Jupyter Notebook, VS Code notebooks, Google Colab and
marimo, with no separate lab extension to install or version-match.

## Why use it instead of `df.head()` or a plotting library

- **The whole DataFrame, not a preview.** The grid virtual-scrolls, so a
  multi-million row frame is browsable, sortable and filterable in place.
- **Exploration without code.** Grouping, pivoting, aggregating, filtering and
  charting are drag-and-drop. Computed columns use a built-in
  [expression language](../explanation/view/config/expressions.md).
- **Reproducible.** Every choice made in the UI is part of `viewer.workspace`,
  so an exploration can be frozen back into the cell:

```python
viewer.restore({
    "plugin": "Heatmap",
    "group_by": ["pickup_hour"],
    "split_by": ["weekday"],
    "columns": ["fare"],
    "aggregates": {"fare": "avg"},
})
```

- **Live.** Host the `Table` yourself, call `table.update()` from another cell
  or thread, and the widget ticks in real time:

```python
import perspective

client = perspective.Server().new_local_client()
table = client.table(df, name="trips")
PerspectivePanel(client, table="trips")
```

## pandas, polars and pyarrow

`pandas.DataFrame`, `polars.DataFrame`, `pyarrow.Table`, Arrow IPC bytes, CSV
strings, and lists or dicts of Python values can all be loaded into a table; see
[DataFrame and Arrow compatibility](../how_to/python/table_data.md).

## Where the data lives

By default the data stays in the Python kernel and the browser is streamed only
the window of rows it is displaying, so very large frames open quickly. For the
most fluid interaction on small and medium data, `mirror` replicates the tables
it names into the browser's WebAssembly engine:

```python
from perspective.widget import PerspectiveViewer

viewer = PerspectiveViewer()
viewer.load(client, mirror=["trips"])
viewer.restore({"table": "trips"})
viewer
```

For frames which strain the kernel's memory, build the table with
[`page_to_disk`](../explanation/table/options.md#page_to_disk) so its columns
are memory-mapped from disk:

```python
table = client.table(df, name="trips", page_to_disk=True)
```

See [Perspective in notebooks](../how_to/python/jupyterlab.md) for more on the
widget.

## From notebook to application

The engine and UI in the notebook are the same ones used in production web
applications. A configuration explored in Jupyter can be saved as JSON and
restored in a `<perspective-viewer>` served from
[Tornado, FastAPI or aiohttp](../how_to/python/websocket.md).
