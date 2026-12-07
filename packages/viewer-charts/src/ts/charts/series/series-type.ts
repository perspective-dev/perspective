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

import {
    parseCssColorList,
    parseCssColorStrict,
    hueSpreadStops,
    parseCssGradientStrict,
    sampleGradient,
    type GradientStop,
} from "../../theme/gradient.ts";

export type ChartType = "bar" | "line" | "scatter" | "area";

/**
 * Per-column null handling for line / area glyphs: gap, linear bridge, half-opacity bridge (lines), or drawn at zero (areas).
 */
export type InterpolateMode = "skip" | "solid" | "transparent" | "zero";

/**
 * Per-column entry inside the viewer's `columns_config` map.
 */
export interface ColumnChartConfig {
    /**
     * "Bar" | "Line" | "Scatter" | "Area" (case-insensitive). Invalid / missing → bar.
     */
    chart_type?: string;

    /**
     * Explicit stack override.
     */
    stack?: boolean;

    /**
     * Force this aggregate onto the secondary (right) Y axis,
     * independent of `autoAltYAxis` and the dual-axis ratio
     * heuristic.
     */
    alt_axis?: boolean;

    /**
     * Interpolation mode for line / area glyphs, default `"skip"`; lines treat `"zero"` as `"solid"` and areas treat `"transparent"` as `"solid"`.
     */
    interpolate?: InterpolateMode;

    /**
     * Single series-color override (`#rrggbb`) — the no-`split_by`
     * shape.
     */
    color?: string;

    /**
     * Discrete color palette cycled over this column's split-generated
     * series — the `split_by` shape.
     */
    palette?: string;

    /**
     * Ridge `facet_mode` only: one `color` for every ridge (`"single"`, the default), one `gradient` sample per ridge, or one `palette` entry per ridge.
     */
    color_mode?: RidgeColorMode;

    /**
     * Ridge `color_mode: "gradient"`: the gradient sampled top ridge to bottom.
     */
    gradient?: string;
}

/**
 * How a column colors its ridges in a ridge `facet_mode`.
 */
export type RidgeColorMode = "single" | "gradient" | "series";

/**
 * Resolve the render glyph for an aggregate base name. Lookup key is the
 * *base* (e.g. `"Sales"`); composite arrow columns like `"North|Sales"`
 * should strip the prefix before calling — the bar pipeline already
 * tracks aggregates as base names, so call sites pass the base directly.
 */
export function resolveChartType(
    aggName: string,
    cfg: Record<string, ColumnChartConfig> | undefined,
    fallback: ChartType = "bar",
): ChartType {
    const raw = cfg?.[aggName]?.chart_type?.toLowerCase?.();
    if (
        raw === "bar" ||
        raw === "line" ||
        raw === "scatter" ||
        raw === "area"
    ) {
        return raw;
    }

    return fallback;
}

/**
 * Resolve whether a series stacks with its aggregate siblings.
 */
export function resolveStack(
    aggName: string,
    chartType: ChartType,
    cfg: Record<string, ColumnChartConfig> | undefined,
): boolean {
    const explicit = cfg?.[aggName]?.stack;
    if (typeof explicit === "boolean") {
        return explicit;
    }

    return chartType === "bar" || chartType === "area";
}

/**
 * Resolve whether a column is pinned to the secondary Y axis via
 * `columns_config[aggName].alt_axis`.
 */
export function resolveAltAxis(
    aggName: string,
    cfg: Record<string, ColumnChartConfig> | undefined,
): boolean {
    return cfg?.[aggName]?.alt_axis === true;
}

/**
 * Resolve a per-series color override from `columns_config`, or `null`
 * when the theme palette applies.
 */
export function resolveSeriesColorOverride(
    series: { aggName: string; splitIdx: number },
    facetActive: boolean,
    cfg: Record<string, ColumnChartConfig> | undefined,
): [number, number, number] | null {
    const entry = cfg?.[series.aggName];
    if (!entry) {
        return null;
    }

    const palette =
        typeof entry.palette === "string"
            ? parsePaletteCached(entry.palette)
            : null;
    if (palette && palette.length > 0) {
        const idx = facetActive ? 0 : series.splitIdx % palette.length;
        return palette[idx];
    }

    if (typeof entry.color === "string") {
        return parseCssColorStrict(entry.color) ?? null;
    }

    return null;
}

const PALETTE_PARSE_CACHE = new Map<
    string,
    Array<[number, number, number]> | null
>();

function parsePaletteCached(
    src: string,
): Array<[number, number, number]> | null {
    let parsed = PALETTE_PARSE_CACHE.get(src);
    if (parsed === undefined) {
        parsed = parseCssColorList(src);
        if (PALETTE_PARSE_CACHE.size > 256) {
            PALETTE_PARSE_CACHE.clear();
        }

        PALETTE_PARSE_CACHE.set(src, parsed);
    }

    return parsed;
}

/**
 * Resolve the interpolation mode for this aggregate.
 */
export function resolveInterpolate(
    aggName: string,
    chartType: ChartType,
    cfg: Record<string, ColumnChartConfig> | undefined,
): InterpolateMode {
    if (chartType !== "line" && chartType !== "area") {
        return "skip";
    }

    const mode = cfg?.[aggName]?.interpolate;
    if (mode === undefined) {
        return "skip";
    }

    if (
        (chartType === "area" && mode === "transparent") ||
        (chartType === "line" && mode === "zero")
    ) {
        return "solid";
    }

    return mode;
}

const GRADIENT_PARSE_CACHE = new Map<string, GradientStop[] | null>();

function parseGradientCached(src: string): GradientStop[] | null {
    let parsed = GRADIENT_PARSE_CACHE.get(src);
    if (parsed === undefined) {
        parsed = parseCssGradientStrict(src);
        if (GRADIENT_PARSE_CACHE.size > 256) {
            GRADIENT_PARSE_CACHE.clear();
        }

        GRADIENT_PARSE_CACHE.set(src, parsed);
    }

    return parsed;
}

/**
 * A ridge-mode series color under its column's `color_mode`: the column `color` (else `themed`), a `palette` entry per ridge, or a `gradient` sample at the ridge's position from top to bottom, where the default gradient fans `themed` across a little hue.
 */
export function resolveRidgeColor(
    series: { aggName: string; splitIdx: number },
    ridges: number,
    themed: [number, number, number],
    theme: {
        seriesPalette: [number, number, number][];
        gradientStops: GradientStop[];
    },
    cfg: Record<string, ColumnChartConfig> | undefined,
): [number, number, number] {
    const entry = cfg?.[series.aggName];
    const p = series.splitIdx;
    const t = ridges > 1 ? p / (ridges - 1) : 0.5;
    switch (entry?.color_mode) {
        case "series": {
            const own =
                typeof entry.palette === "string"
                    ? parsePaletteCached(entry.palette)
                    : null;
            const palette = own && own.length > 0 ? own : theme.seriesPalette;
            if (palette.length > 0) {
                return palette[p % palette.length];
            }

            const c = sampleGradient(theme.gradientStops, t);
            return [c[0], c[1], c[2]];
        }

        case "gradient": {
            const stops =
                (typeof entry.gradient === "string"
                    ? parseGradientCached(entry.gradient)
                    : null) ?? hueSpreadStops(themed);
            const c = sampleGradient(stops, t);
            return [c[0], c[1], c[2]];
        }

        default:
            return (
                (typeof entry?.color === "string"
                    ? parseCssColorStrict(entry.color)
                    : null) ?? themed
            );
    }
}
