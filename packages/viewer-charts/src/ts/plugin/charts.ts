// ┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
// ┃ ██████ ██████ ██████       █      █      █      █      █ █▄  ▀███ █       ┃
// ┃ ▄▄▄▄▄█ █▄▄▄▄▄ ▄▄▄▄▄█  ▀▀▀▀▀█▀▀▀▀▀ █ ▀▀▀▀▀█ ████████▌▐███ ███▄  ▀█ █ ▀▀▀▀▀ ┃
// ┃ █▀▀▀▀▀ █▀▀▀▀▀ █▀██▀▀ ▄▄▄▄▄ █ ▄▄▄▄▄█ ▄▄▄▄▄█ ████████▌▐███ █████▄   █ ▄▄▄▄▄ ┃
// ┃ █      ██████ █  ▀█▄       █ ██████      █      ███▌▐███ ███████▄ █       ┃
// ┣━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┫
// ┃ Copyright (c) 2017, the Perspective Authors.                              ┃
// ┃ ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌ ┃
// ┃ This file is part of the Perspective library, distributed under the terms ┃
// ┃ of the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0). ┃
// ┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛

import type { PluginConfig } from "../charts/chart.ts";

export type ChartType = "bar" | "line" | "scatter" | "area";

export type PluginChartType = ChartType | "candlestick" | "ohlc" | "box";

/**
 * Subset of `PluginConfig` keys that a chart impl actually consumes.
 * Drives `plugin_config_schema()` filtering — the host only renders
 * the controls listed here, and `plugin.restore({ plugin_config })`
 * still hands the full struct to the worker (other keys are inert).
 */
export type PluginConfigField = keyof PluginConfig;

export interface ChartTypeConfig {
    name: string;
    tag: string;
    category: string;
    selectMode: "select" | "toggle";
    initial: {
        count: number;
        names: string[];

        /** The aggregate each named slot suggests for a column placed in it. */
        aggregates?: (string | null)[];
    };
    max_cells: number;
    max_columns: number;
    default_chart_type?: PluginChartType;

    /**
     * Plugin-config keys this chart type renders controls for. Empty
     * for plugins with no global settings (heatmap / treemap /
     * sunburst). See {@link PluginConfig} for field semantics.
     */
    applicable_plugin_fields: readonly PluginConfigField[];

    /**
     * The `facet_mode` variants this chart type offers; the two
     * `last_group_by_*` modes need the series band pipeline, so only
     * the series family lists them. Defaults to {@link FACET_MODES}.
     */
    facet_modes?: readonly PluginConfig["facet_mode"][];

    /**
     * The `facet_axis_mode` variants this chart type offers. Map charts
     * keep both axes on one scale, so they list only `"shared"` and
     * `"independent"`. Defaults to {@link FACET_AXIS_MODES}.
     */
    facet_axis_modes?: readonly PluginConfig["facet_axis_mode"][];

    /**
     * What `group_by` DRAWS in this chart, e.g. `"X Axis"` for the
     * Y-series charts. Omitted where the field has no visual role of
     * its own and is a plain aggregation key — the X/Y and map charts,
     * whose axes both come from `columns`.
     *
     * The `group_by` counterpart of `initial.names`: one declaration
     * says what every view field draws, so the settings UI's labels and
     * the agent's `list_plugins` contract read the same source instead
     * of restating the mapping.
     */
    group_by_role?: string;

    /** What `split_by` DRAWS in this chart. See {@link group_by_role}. */
    split_by_role?: string;

    /**
     * Set on the charts that CONNECT their points in row order, so the
     * view's row order shows up in the drawing: without a `sort` the
     * line follows the table's natural order, which reads as a tangle
     * unless the rows already arrive ordered along the X axis. The point
     * charts (scatter, density) are unaffected, and a pre-ordered table
     * needs no `sort` — which is why this is declared per chart rather
     * than inferred from an empty `sort`.
     */
    connects_row_order?: boolean;

    /**
     * Per-chart-type overrides for `DEFAULT_PLUGIN_CONFIG`. Used when a
     * field's sensible default differs by chart family — currently
     * `include_zero` (true for Y Bar / Y Area / X Bar, false for line
     * / scatter / cartesian / financial) and `facet_mode` ("overlay"
     * for the band-pipeline families — series / financial — whose
     * historical split_by rendering is the single stacked/colored
     * plot; "grid" elsewhere). Applied at schema generation and at
     * `restore({})` so the effective default matches the surfaced UI
     * default.
     */
    plugin_field_defaults?: Partial<PluginConfig>;
}

const SERIES = "Series Charts";
const CART = "Cartesian Charts";
const HIER = "Hierarchical Charts";
const FIN = "Financial Charts";
const MAP = "Map Charts";
const X_AXIS = ["X Axis"];
const Y_AXIS = ["Y Axis"];
const SELECT = "select";
const TOGGLE = "toggle";

const DEFAULT_MAX_CELLS = 10_000_000;
const DEFAULT_MAX_COLUMNS = 10_000;

//  Plugin-config field sets, by chart family.
//
export const LEGEND_FIELDS: readonly PluginConfigField[] = [
    "legend_mode",
    "legend_size_mode",
    "legend_width_px",
    "legend_height_px",
    "legend_anchor",
    "legend_x",
    "legend_y",
    "legend_opacity",
];

export const TOOLTIP_FIELDS: readonly PluginConfigField[] = [
    "tooltip_max_column_px",
    "tooltip_opacity",
    "tooltip_commands",
];

// Series charts paint bars / lines / scatter / area glyphs (selected
// per-column via `chart_type`), so the union covers every glyph that
// might appear. `auto_alt_y_axis` + `series_zoom_mode` are Series-only.
const SERIES_FIELDS: readonly PluginConfigField[] = [
    "auto_alt_y_axis",
    "facet_mode",
    "facet_axis_mode",
    "series_zoom_mode",
    "include_zero",
    "domain_mode",
    "line_width_px",
    "point_size_px",
    "band_inner_frac",
    "bar_inner_pad",
    "group_pad",
    ...LEGEND_FIELDS,
    ...TOOLTIP_FIELDS,
];

// Vertical series charts add step lines and the ridge `facet_mode`
// knobs, which the schema shows only while a ridge mode is active.
const SERIES_Y_FIELDS: readonly PluginConfigField[] = [
    ...SERIES_FIELDS,
    "line_shape",
    "area_opacity",
    "ridge_overlap",
    "ridge_scale",
];

// The band pipeline's historical split_by rendering is a single plot
// (splits stacked / colored in place), so the series family defaults
// `facet_mode` to "overlay" — grid faceting is the opt-in. Cartesian
// charts keep the global "grid" default from `DEFAULT_PLUGIN_CONFIG`.
const SERIES_DEFAULTS: Partial<PluginConfig> = { facet_mode: "overlay" };

export const FACET_MODES: readonly PluginConfig["facet_mode"][] = [
    "grid",
    "overlay",
];

export const FACET_AXIS_MODES: readonly PluginConfig["facet_axis_mode"][] = [
    "shared",
    "independent_x",
    "independent_y",
    "independent",
];

// Maps lock the aspect ratio, which ties the two axes to one scale: a
// cell can fit its own region or share the grid's, but not one axis of
// each.
const MAP_FACET_AXIS_MODES: readonly PluginConfig["facet_axis_mode"][] = [
    "shared",
    "independent",
];

const SERIES_X_FACET_MODES: readonly PluginConfig["facet_mode"][] = [
    ...FACET_MODES,
    "last_group_by_grid",
    "last_group_by_overlay",
];

const SERIES_Y_FACET_MODES: readonly PluginConfig["facet_mode"][] = [
    ...FACET_MODES,
    "ridge",
    "last_group_by_grid",
    "last_group_by_overlay",
    "last_group_by_ridge",
];

// Bar / area series glyphs grow from the zero baseline, so the value
// axis must enclose 0 to render correctly. Line / scatter glyphs have
// no such constraint — their default `include_zero` stays `false`.
const ZERO_ANCHORED_DEFAULTS: Partial<PluginConfig> = {
    ...SERIES_DEFAULTS,
    include_zero: true,
};

// Pure Cartesian (X/Y Scatter, X/Y Line) — no categorical axis, so no
// band geometry; gets the facet-routing variant of zoom_mode.
const CARTESIAN_FIELDS: readonly PluginConfigField[] = [
    "facet_mode",
    "facet_axis_mode",
    "facet_zoom_mode",
    "domain_mode",
    "line_width_px",
    "point_size_px",
    ...LEGEND_FIELDS,
    ...TOOLTIP_FIELDS,
];

// Candlestick/OHLC share the categorical-X build pipeline (band slots)
// and add their two stroke widths.
const FIN_FIELDS: readonly PluginConfigField[] = [
    "facet_mode",
    "facet_axis_mode",
    "series_zoom_mode",
    "domain_mode",
    "band_inner_frac",
    "bar_inner_pad",
    "wick_width_px",
    "ohlc_line_width_px",
    ...TOOLTIP_FIELDS,
];

const BOX_FIELDS: readonly PluginConfigField[] = [
    "facet_mode",
    "facet_axis_mode",
    "series_zoom_mode",
    "domain_mode",
    "band_inner_frac",
    "bar_inner_pad",
    "wick_width_px",
    ...LEGEND_FIELDS,
    ...TOOLTIP_FIELDS,
];

const TREE_FIELDS: readonly PluginConfigField[] = [
    ...LEGEND_FIELDS,
    ...TOOLTIP_FIELDS,
];

// Heatmap
const HEATMAP_FIELDS: readonly PluginConfigField[] = [
    "facet_zoom_mode",
    ...LEGEND_FIELDS,
    ...TOOLTIP_FIELDS,
];

// Map — reuses the cartesian build pipeline with a Mercator
// projection hook. Carries the basemap controls (`map_tile_provider`,
// `map_tile_alpha`) plus the relevant glyph-styling fields the
// underlying chart type already uses. Density-on-map adds the four
// gradient knobs on top.
const MAP_BASE_FIELDS: readonly PluginConfigField[] = [
    "facet_mode",
    "facet_axis_mode",
    "facet_zoom_mode",
    "domain_mode",
    "map_tile_provider",
    "map_tile_alpha",
    "numeric_axes",
    ...LEGEND_FIELDS,
    ...TOOLTIP_FIELDS,
];
const MAP_SCATTER_FIELDS: readonly PluginConfigField[] = [
    ...MAP_BASE_FIELDS,
    "point_size_px",
];
const MAP_LINE_FIELDS: readonly PluginConfigField[] = [
    ...MAP_BASE_FIELDS,
    "line_width_px",
];
const MAP_DENSITY_FIELDS: readonly PluginConfigField[] = [
    ...MAP_BASE_FIELDS,
    "gradient_color_mode",
    "gradient_radius_px",
    "gradient_intensity",
    "gradient_heat_max",
];

// Density — shares the cartesian build pipeline (X/Y numeric
// with an optional Color column), then routes through the density-field
// glyph. Reuses the cartesian facet/zoom controls and adds the three
// shader-specific knobs.
const DENSITY_FIELDS: readonly PluginConfigField[] = [
    "facet_mode",
    "facet_axis_mode",
    "facet_zoom_mode",
    "domain_mode",
    "gradient_color_mode",
    "gradient_radius_px",
    "gradient_intensity",
    "gradient_heat_max",
    ...LEGEND_FIELDS,
    ...TOOLTIP_FIELDS,
];

function make(
    name: string,
    tag: string,
    category: string,
    selectMode: "select" | "toggle",
    count: number,
    names: readonly string[],
    applicable_plugin_fields: readonly PluginConfigField[],
    overrides?: Partial<
        Pick<
            ChartTypeConfig,
            | "max_cells"
            | "max_columns"
            | "default_chart_type"
            | "plugin_field_defaults"
            | "facet_modes"
            | "facet_axis_modes"
            | "group_by_role"
            | "split_by_role"
            | "connects_row_order"
        >
    > & { aggregates?: readonly (string | null)[] },
): ChartTypeConfig {
    return {
        name,
        tag,
        category,
        selectMode,
        initial: {
            count,
            names: names as string[],
            ...(overrides?.aggregates
                ? { aggregates: [...overrides.aggregates] }
                : {}),
        },
        max_cells: overrides?.max_cells ?? DEFAULT_MAX_CELLS,
        max_columns: overrides?.max_columns ?? DEFAULT_MAX_COLUMNS,
        applicable_plugin_fields,
        ...(overrides?.default_chart_type
            ? { default_chart_type: overrides.default_chart_type }
            : {}),
        ...(overrides?.plugin_field_defaults
            ? { plugin_field_defaults: overrides.plugin_field_defaults }
            : {}),
        ...(overrides?.facet_modes
            ? { facet_modes: overrides.facet_modes }
            : {}),
        ...(overrides?.facet_axis_modes
            ? { facet_axis_modes: overrides.facet_axis_modes }
            : {}),
        ...(overrides?.group_by_role
            ? { group_by_role: overrides.group_by_role }
            : {}),
        ...(overrides?.split_by_role
            ? { split_by_role: overrides.split_by_role }
            : {}),
        ...(overrides?.connects_row_order
            ? { connects_row_order: overrides.connects_row_order }
            : {}),
    };
}

const FIN_NAMES = ["Open", "Close", "High", "Low", "Tooltip"];
const BOX_NAMES = ["Median", "Q1", "Q3", "Low", "High", "Tooltip"];
const HIER_NAMES = ["Size", "Color", "Tooltip"];
const FIN_AGGREGATES = ["first", "last", "high", "low", null];
const BOX_AGGREGATES = ["median", "q1", "q3", "min", "max", null];
const MAP_AGGREGATES = ["avg", "avg"];

const SERIES_Y_ROLES = {
    group_by_role: "X Axis",
    split_by_role: "Series",
    facet_modes: SERIES_Y_FACET_MODES,
};
const SERIES_X_ROLES = {
    group_by_role: "Y Axis",
    split_by_role: "Series",
    facet_modes: SERIES_X_FACET_MODES,
};
const CART_ROLES = {};
const HIER_ROLES = { group_by_role: "Hierarchy", split_by_role: "Facets" };
const HEATMAP_ROLES = { group_by_role: "X Axis", split_by_role: "Y Axis" };
const FIN_ROLES = { group_by_role: "X Axis", split_by_role: "Series" };
const MAP_ROLES = {
    aggregates: MAP_AGGREGATES,
    facet_axis_modes: MAP_FACET_AXIS_MODES,
};

const CHARTS: ChartTypeConfig[] = [
    make("X Bar", "x-bar", SERIES, SELECT, 1, X_AXIS, SERIES_FIELDS, {
        ...SERIES_X_ROLES,
        default_chart_type: "bar",
        plugin_field_defaults: ZERO_ANCHORED_DEFAULTS,
    }),
    make("Y Bar", "y-bar", SERIES, SELECT, 1, Y_AXIS, SERIES_Y_FIELDS, {
        ...SERIES_Y_ROLES,
        default_chart_type: "bar",
        plugin_field_defaults: ZERO_ANCHORED_DEFAULTS,
    }),
    make("Y Line", "y-line", SERIES, SELECT, 1, Y_AXIS, SERIES_Y_FIELDS, {
        ...SERIES_Y_ROLES,
        default_chart_type: "line",
        plugin_field_defaults: SERIES_DEFAULTS,
    }),
    make("Y Scatter", "y-scatter", SERIES, SELECT, 1, Y_AXIS, SERIES_Y_FIELDS, {
        ...SERIES_Y_ROLES,
        default_chart_type: "scatter",
        plugin_field_defaults: SERIES_DEFAULTS,
    }),
    make("Y Area", "y-area", SERIES, SELECT, 1, Y_AXIS, SERIES_Y_FIELDS, {
        ...SERIES_Y_ROLES,
        default_chart_type: "area",
        plugin_field_defaults: ZERO_ANCHORED_DEFAULTS,
    }),
    // make("Ridgeline", "ridgeline", SERIES, SELECT, 1, Y_AXIS, SERIES_Y_FIELDS, {
    //     ...SERIES_Y_ROLES,
    //     split_by_role: "Ridges",
    //     default_chart_type: "area",
    //     plugin_field_defaults: {
    //         ...ZERO_ANCHORED_DEFAULTS,
    //         facet_mode: "ridge",
    //     },
    // }),
    make(
        "X/Y Scatter",
        "scatter",
        CART,
        TOGGLE,
        2,
        ["X Axis", "Y Axis", "Color", "Size", "Label", "Tooltip"],
        CARTESIAN_FIELDS,
        { ...CART_ROLES },
    ),
    make(
        "X/Y Line",
        "line",
        CART,
        SELECT,
        2,
        ["X Axis", "Y Axis", "Tooltip"],
        CARTESIAN_FIELDS,
        { ...CART_ROLES, connects_row_order: true },
    ),
    make(
        "Density",
        "density",
        CART,
        TOGGLE,
        2,
        ["X Axis", "Y Axis", "Color", "Tooltip"],
        DENSITY_FIELDS,
        { ...CART_ROLES },
    ),
    make("Treemap", "treemap", HIER, TOGGLE, 1, HIER_NAMES, TREE_FIELDS, {
        ...HIER_ROLES,
        plugin_field_defaults: { legend_mode: "sidebar" },
    }),
    make("Sunburst", "sunburst", HIER, TOGGLE, 1, HIER_NAMES, TREE_FIELDS, {
        ...HIER_ROLES,
    }),
    make("Heatmap", "heatmap", HIER, SELECT, 1, ["Color"], HEATMAP_FIELDS, {
        ...HEATMAP_ROLES,
        plugin_field_defaults: { legend_mode: "sidebar" },
    }),
    make("Box", "box", FIN, TOGGLE, 1, BOX_NAMES, BOX_FIELDS, {
        ...FIN_ROLES,
        aggregates: BOX_AGGREGATES,
        default_chart_type: "box",
        plugin_field_defaults: SERIES_DEFAULTS,
    }),
    make("Candlestick", "candlestick", FIN, TOGGLE, 1, FIN_NAMES, FIN_FIELDS, {
        ...FIN_ROLES,
        aggregates: FIN_AGGREGATES,
        default_chart_type: "candlestick",
        plugin_field_defaults: SERIES_DEFAULTS,
    }),
    make("OHLC", "ohlc", FIN, TOGGLE, 1, FIN_NAMES, FIN_FIELDS, {
        ...FIN_ROLES,
        aggregates: FIN_AGGREGATES,
        default_chart_type: "ohlc",
        plugin_field_defaults: SERIES_DEFAULTS,
    }),
    make(
        "Map Scatter",
        "map-scatter",
        MAP,
        TOGGLE,
        2,
        ["Longitude", "Latitude", "Color", "Size", "Label", "Tooltip"],
        MAP_SCATTER_FIELDS,
        { ...MAP_ROLES },
    ),
    make(
        "Map Line",
        "map-line",
        MAP,
        SELECT,
        2,
        ["Longitude", "Latitude", "Tooltip"],
        MAP_LINE_FIELDS,
        { ...MAP_ROLES, connects_row_order: true },
    ),
    make(
        "Map Density",
        "map-density",
        MAP,
        TOGGLE,
        2,
        ["Longitude", "Latitude", "Color", "Tooltip"],
        MAP_DENSITY_FIELDS,
        { ...MAP_ROLES },
    ),
];

export default CHARTS;
