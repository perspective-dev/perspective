# `@perspective-dev/viewer-charts`

[![npm](https://img.shields.io/npm/v/@perspective-dev/viewer-charts.svg?style=for-the-badge)](https://www.npmjs.com/package/@perspective-dev/viewer-charts)

WebGL charts for large and streaming datasets. It is the charting plugin set for
`<perspective-viewer>`.

Perspective is an open-source data grid, pivot table and charting component for
large, real-time and streaming datasets.

Chart types: X Bar, Y Bar, Y Line, Y Area, Y Scatter, Box, X/Y Scatter, X/Y
Line, Heatmap, Treemap, Sunburst, Candlestick, OHLC, and tile-based Map Scatter,
Map Line and Map Density.

- Rendered with WebGL, so scatter plots and heatmaps stay interactive at dataset
  sizes where SVG and canvas charts stall.
- Charts redraw incrementally as the underlying `Table` updates in real time.
- Every chart is driven by the same pivot, filter, sort and expression
  configuration as the data grid, and users can switch between them freely.

## Usage

Importing the package registers the plugins with `<perspective-viewer>`:

```html
<link
    rel="stylesheet"
    crossorigin="anonymous"
    href="https://cdn.jsdelivr.net/npm/@perspective-dev/viewer/dist/css/themes.css"
/>

<perspective-viewer style="height: 600px"></perspective-viewer>

<script type="module">
    import "https://cdn.jsdelivr.net/npm/@perspective-dev/viewer/dist/cdn/perspective-viewer.js";
    import "https://cdn.jsdelivr.net/npm/@perspective-dev/viewer-datagrid/dist/cdn/perspective-viewer-datagrid.js";
    import "https://cdn.jsdelivr.net/npm/@perspective-dev/viewer-charts/dist/cdn/perspective-viewer-charts.js";
    import perspective from "https://cdn.jsdelivr.net/npm/@perspective-dev/client/dist/cdn/perspective.js";

    const worker = await perspective.worker();
    const table = worker.table("x,y\n1,2\n3,4");
    document.querySelector("perspective-viewer").load(table);
</script>
```

With a bundler:

```javascript
import "@perspective-dev/viewer";
import "@perspective-dev/viewer-charts";
```

```javascript
await viewer.restore({
    plugin: "Treemap",
    group_by: ["Category", "Sub-Category"],
    columns: ["Sales"],
});
```

`plugin_config.facet_mode: "ridge"` draws a ridgeline chart: one ridge per
`split_by` value, stacked down the plot so that each ridge overlaps the one
above it. `Y Bar`, `Y Line`, `Y Scatter` and `Y Area` offer it (`X Bar` does
not), and `Y Area` gives the classic filled ridges. The X axis is `group_by`.
For a distribution per category, bucket the value in `group_by` and count it:

```javascript
await viewer.restore({
    plugin: "Y Area",
    plugin_config: { facet_mode: "ridge" },
    group_by: ["Profit Bin"],
    split_by: ["Sub-Category"],
    columns: ["Profit"],
    aggregates: { Profit: "count" },
    expressions: { "Profit Bin": 'bucket("Profit", 20)' },
    filter: [
        ["Profit", ">", -200],
        ["Profit", "<", 200],
    ],
    columns_config: { Profit: { interpolate: "zero" } },
});
```

An empty bucket arrives as `null`, and area glyphs leave a gap at `null` by
default. `interpolate: "zero"` draws it at 0 instead, which is what an empty
bucket means for a count.

`plugin_config.ridge_overlap` sets how many rows above its own a ridge reaches,
and `ridge_scale: "independent"` scales each ridge to its own maximum. Each
column colors every ridge alike by default; `columns_config[col].color_mode`
`"gradient"` samples `gradient` from the top ridge to the bottom one, and
`"series"` takes one `palette` color per ridge. Both fall back to the theme.
With `facet_mode: "last_group_by_ridge"`, the last `group_by` level becomes the
ridges instead of `split_by`. `ridge_overlap`, `ridge_scale` and `color_mode`
appear in the settings only while a ridge mode is selected.

`plugin_config.facet_mode: "grid"` draws one small chart per `split_by` value.
By default every cell shares one X and one Y extent, so the cells compare
directly. `facet_axis_mode` lets each cell fit its own data instead, which keeps
a split of small values readable next to a split of large ones:

```javascript
await viewer.restore({
    plugin: "Y Bar",
    plugin_config: { facet_mode: "grid", facet_axis_mode: "independent_y" },
    group_by: ["Region"],
    split_by: ["Category"],
    columns: ["Sales"],
});
```

`"independent_x"` and `"independent_y"` free one axis, `"independent"` frees
both, and `"shared"` is the default. An independent axis is drawn in every cell;
a shared one keeps its single band at the edge of the grid. Zoom stays linked:
every cell moves by the same share of its own range, unless
`facet_zoom_mode: "independent"` gives each cell its own zoom. `include_zero`,
`domain_mode: "expand"` and the value-axis refit of `series_zoom_mode` apply per
cell.

On the bar, line, area, candlestick and box charts, the independent category
axis crops each cell to the span from its first to its last category with data.
A string axis on `X/Y Scatter` and `X/Y Line`, and a categorical value axis,
always stay shared. A cell that is empty or holds a single value uses the shared
extent. The map charts offer `"shared"` and `"independent"` only, since a map
keeps both axes at one scale. `Heatmap`, `Treemap` and `Sunburst` have no such
setting, and it does nothing when the splits overlay in one plot.

`Box` draws its median, quartiles and whiskers from five column slots (`Median`,
`Q1`, `Q3`, `Low`, `High`), each an aggregate the engine computes. To summarize
one column, alias it with rename expressions and give each alias its own
aggregate:

```javascript
await viewer.restore({
    plugin: "Box",
    group_by: ["Category"],
    columns: ["Sales", "Sales 1", "Sales 2", "Sales 3", "Sales 4"],
    expressions: {
        "Sales 1": '"Sales"',
        "Sales 2": '"Sales"',
        "Sales 3": '"Sales"',
        "Sales 4": '"Sales"',
    },
    aggregates: {
        Sales: "median",
        "Sales 1": "q1",
        "Sales 2": "q3",
        "Sales 3": "min",
        "Sales 4": "max",
    },
});
```

In the settings panel the slots suggest these aggregates themselves: a column
dropped on `Q1` is aggregated by `q1` unless you have already chosen its
aggregate. `Candlestick` and `OHLC` suggest `first`, `last`, `high` and `low`,
and the map charts suggest `avg` for `Longitude` and `Latitude`. A config passed
to `restore()` is taken as written.

## Documentation

- [Project site and live examples](https://perspective-dev.github.io/)
- [User guide](https://perspective-dev.github.io/guide/)
- [Example gallery](https://perspective-dev.github.io/gallery/index.html)
- [GitHub](https://github.com/perspective-dev/perspective)
