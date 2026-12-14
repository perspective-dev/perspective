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

import { parseCSSColorToVec3 } from "../utils/css.ts";
import { parseCssGradient, type GradientStop } from "./gradient.ts";

export type { GradientStop } from "./gradient.ts";

function clampOpacity(v: number): number {
    if (!isFinite(v)) {
        return 0.5;
    }

    if (v < 0) {
        return 0;
    }

    if (v > 1) {
        return 1;
    }

    return v;
}

function clampGap(v: number): number {
    if (!isFinite(v) || v < 0) {
        return 1;
    }

    return v;
}

export interface FontRole {
    css: string;
    px: number;
    weight: string;
    family: string;
}

/**
 * The canvas font shorthand of `role` at a different pixel size.
 */
export function fontAt(role: FontRole, px: number): string {
    return `${role.weight ? `${role.weight} ` : ""}${px}px ${role.family}`;
}

export interface ThemeFonts {
    tick: FontRole;
    axisLabel: FontRole;
    legend: FontRole;
    legendHeader: FontRole;
    tooltip: FontRole;
    badge: FontRole;
}

export type GridlineMarks = "none" | "cross";

export interface Theme {
    fontFamily: string;

    /**
     * Family for axis titles, legend headers and badges.
     * `--psp-charts--label--font-family`, falling back to `fontFamily`.
     */
    labelFontFamily: string;

    /**
     * Canvas font shorthand and pixel size per text role.
     * `--psp-charts--<role>--font-size` and `--font-weight`.
     */
    fonts: ThemeFonts;

    /**
     * Stroke width of gridlines, `0` to draw none.
     * `--psp-charts--gridline--width`.
     */
    gridlineWidth: number;

    /**
     * Dash pattern of gridlines, empty for solid.
     * `--psp-charts--gridline--dash`.
     */
    gridlineDash: number[];

    /**
     * Line cap of gridlines and registration marks.
     * `--psp-charts--gridline--cap`.
     */
    gridlineCap: CanvasLineCap;

    /**
     * `"cross"` draws a mark at each tick intersection in place of gridlines.
     * `--psp-charts--gridline--marks`.
     */
    gridlineMarks: GridlineMarks;

    /**
     * Arm-to-arm span of a registration mark.
     * `--psp-charts--gridline--mark-size`.
     */
    gridlineMarkSize: number;

    /**
     * Stroke width of axis lines. `--psp-charts--axis-lines--width`.
     */
    axisLineWidth: number;

    /**
     * Stroke width of axis tick marks. `--psp-charts--axis-ticks--width`.
     */
    tickWidth: number;

    /**
     * Length of axis tick marks. `--psp-charts--axis-ticks--length`.
     */
    tickLength: number;

    /**
     * Gap between a tick mark and its label. `--psp-charts--axis-labels--gap`.
     */
    labelGap: number;

    /**
     * Dash pattern of the hover crosshair. `--psp-charts--crosshair--dash`.
     */
    crosshairDash: number[];

    /**
     * Color of the line at zero on a numeric axis, empty to draw none.
     * `--psp-charts--zero-line--color`.
     */
    zeroLineColor: string;

    /**
     * Stroke width of the zero line. `--psp-charts--zero-line--width`.
     */
    zeroLineWidth: number;

    /**
     * Color of the rectangle around the plot, empty to draw none.
     * `--psp-charts--plot-frame--color`.
     */
    plotFrameColor: string;

    /**
     * Stroke width of the plot frame. `--psp-charts--plot-frame--width`.
     */
    plotFrameWidth: number;

    tickColor: string;
    labelColor: string;
    axisLineColor: string;
    gridlineColor: string;
    backgroundColor: string;

    gradientStops: GradientStop[];
    legendText: string;
    legendBorder: string;
    tooltipBg: string;
    tooltipText: string;
    tooltipBorder: string;

    /**
     * Fill opacity for area glyphs. `--psp-charts--area--opacity`.
     */
    areaOpacity: number;

    /**
     * Pixel gap between heatmap cells. Controls the inset applied in the
     * heatmap vertex shader so neighbouring cells remain visually
     * distinguishable. `--psp-charts--heatmap-gap--px`.
     */
    heatmapGapPx: number;

    /**
     * Pixel gap between sunburst arcs (both radial — between ring
     * levels — and angular — between siblings). Works the same way as
     * `heatmapGapPx`: a symmetric inset in the vertex shader so the
     * transparent background shows through as a border.
     * `--psp-charts--sunburst-gap--px`.
     */
    sunburstGapPx: number;

    /**
     * Discrete series palette read from `--psp-charts--series-N--color`
     * (N = 1, 2, …). Empty when no palette is defined — callers should
     * fall back to `gradientStops` sampling in that case.
     */
    seriesPalette: [number, number, number][];
}

/**
 * Plain map of CSS variable name → resolved value. Produced on the
 * main thread via `snapshotThemeVars` and shipped to the worker
 * Renderer (which has no DOM and can't call `getComputedStyle`).
 */
export type ThemeSnapshot = Record<string, string>;

function parsePx(raw: string | undefined, fallback: number): number {
    const v = parseFloat(raw ?? "");
    return isFinite(v) && v >= 0 ? v : fallback;
}

function parseDash(raw: string | undefined, fallback: number[]): number[] {
    if (!raw) {
        return fallback;
    }

    if (raw === "none") {
        return [];
    }

    const out = raw
        .split(/[\s,]+/)
        .map(parseFloat)
        .filter((v) => isFinite(v) && v >= 0);

    return out.length > 0 ? out : fallback;
}

function parseCap(raw: string | undefined): CanvasLineCap {
    return raw === "round" || raw === "square" ? raw : "butt";
}

function fontRole(
    vars: ThemeSnapshot,
    role: string,
    family: string,
    px: number,
    weight: string,
): FontRole {
    const out: FontRole = {
        css: "",
        px: parsePx(vars[`--psp-charts--${role}--font-size`], px),
        weight: vars[`--psp-charts--${role}--font-weight`] || weight,
        family,
    };

    out.css = fontAt(out, out.px);
    return out;
}

/**
 * Decode a `ThemeSnapshot` into the parsed `Theme` the renderer
 * consumes. Workers reach this from a serialized snapshot; host code
 * snapshots from the live DOM via `theme-snapshot.ts` and feeds it
 * through here.
 */
export function resolveThemeFromVars(vars: ThemeSnapshot): Theme {
    const get = (prop: string, fallback: string): string =>
        vars[prop] || fallback;

    const gradientSrc =
        vars["--psp-charts--gradient--background"] ||
        vars["--psp-charts--full-gradient--background"] ||
        "linear-gradient(#0366d6 0%, #ff7f0e 100%)";

    const gradientStops = parseCssGradient(gradientSrc);
    const seriesPalette: [number, number, number][] = [];
    for (let i = 1; ; i++) {
        const raw = vars[`--psp-charts--series-${i}--color`];
        if (!raw) {
            break;
        }

        seriesPalette.push(parseCSSColorToVec3(raw));
    }

    const fontFamily = get(
        "--psp-charts--font-family",
        get("font-family", "monospace"),
    );

    const labelFontFamily = get("--psp-charts--label--font-family", fontFamily);
    return {
        fontFamily,
        labelFontFamily,
        fonts: {
            tick: fontRole(vars, "tick", fontFamily, 11, ""),
            axisLabel: fontRole(vars, "axis-label", labelFontFamily, 13, ""),
            legend: fontRole(vars, "legend", fontFamily, 11, ""),
            legendHeader: fontRole(
                vars,
                "legend-header",
                labelFontFamily,
                10,
                "bold",
            ),
            tooltip: fontRole(vars, "tooltip", fontFamily, 11, ""),
            badge: fontRole(vars, "badge", labelFontFamily, 11, ""),
        },
        gridlineWidth: parsePx(vars["--psp-charts--gridline--width"], 1),
        gridlineDash: parseDash(vars["--psp-charts--gridline--dash"], []),
        gridlineCap: parseCap(vars["--psp-charts--gridline--cap"]),
        gridlineMarks:
            vars["--psp-charts--gridline--marks"] === "cross"
                ? "cross"
                : "none",
        gridlineMarkSize: parsePx(vars["--psp-charts--gridline--mark-size"], 8),
        axisLineWidth: parsePx(vars["--psp-charts--axis-lines--width"], 1),
        tickWidth: parsePx(vars["--psp-charts--axis-ticks--width"], 1),
        tickLength: parsePx(vars["--psp-charts--axis-ticks--length"], 5),
        labelGap: parsePx(vars["--psp-charts--axis-labels--gap"], 3),
        crosshairDash: parseDash(vars["--psp-charts--crosshair--dash"], [4, 4]),
        zeroLineColor: get("--psp-charts--zero-line--color", ""),
        zeroLineWidth: parsePx(vars["--psp-charts--zero-line--width"], 1),
        plotFrameColor: get("--psp-charts--plot-frame--color", ""),
        plotFrameWidth: parsePx(vars["--psp-charts--plot-frame--width"], 1),
        backgroundColor: get(
            "--psp--background-color",
            "rgba(255, 255, 255, 1)",
        ),
        tickColor: get(
            "--psp-charts--axis-ticks--color",
            "rgba(160, 0, 0, 0.8)",
        ),
        labelColor: get("--psp--color", "rgba(180, 0, 0, 0.9)"),
        axisLineColor: get(
            "--psp-charts--axis-lines--color",
            "rgba(160, 0, 0, 0.4)",
        ),
        gridlineColor: get(
            "--psp-charts--gridline--color",
            "rgba(255, 0, 0, 1)",
        ),
        gradientStops,
        legendText: get(
            "--psp-charts--legend--color",
            "rgba(180, 180, 180, 0.9)",
        ),
        legendBorder: get(
            "--psp-charts--legend-border--color",
            "rgba(128,128,128,0.3)",
        ),
        tooltipBg: get(
            "--psp-charts--tooltip--background",
            "rgba(155,155,155,0.8)",
        ),
        tooltipText: get("--psp-charts--tooltip--color", "#161616"),
        tooltipBorder: get("--psp-charts--tooltip--border-color", "#fff"),
        areaOpacity: clampOpacity(
            parseFloat(get("--psp-charts--area--opacity", "0.85")),
        ),
        heatmapGapPx: clampGap(
            parseFloat(get("--psp-charts--heatmap-gap--px", "0")),
        ),
        sunburstGapPx: clampGap(
            parseFloat(get("--psp-charts--sunburst-gap--px", "1")),
        ),
        seriesPalette,
    };
}
