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

import type { Context2D } from "../charts/canvas-types.ts";
import type { PlotRect } from "../layout/plot-layout.ts";
import type { Theme } from "../theme/theme.ts";

/**
 * One horizontal row of numeric axis ticks + labels at CSS-pixel `axisY`.
 * `side` selects tick direction (down into the bottom margin or up into
 * the top margin) and the corresponding label baseline. Caller owns
 * `strokeStyle`, `fillStyle` and `font`.
 */
export function drawXTickRow(
    ctx: Context2D,
    plot: PlotRect,
    ticks: number[],
    axisY: number,
    side: "top" | "bottom",
    xToPixel: (v: number) => number,
    format: (v: number) => string,
    theme: Theme,
): void {
    const dir = side === "bottom" ? 1 : -1;
    ctx.textAlign = "center";
    ctx.textBaseline = side === "bottom" ? "top" : "bottom";
    ctx.lineWidth = theme.tickWidth;
    const labelOffset = dir * (theme.tickLength + theme.labelGap);
    for (const tick of ticks) {
        const px = xToPixel(tick);
        if (px < plot.x - 1 || px > plot.x + plot.width + 1) {
            continue;
        }

        ctx.beginPath();
        ctx.moveTo(px, axisY);
        ctx.lineTo(px, axisY + dir * theme.tickLength);
        ctx.stroke();
        ctx.fillText(format(tick), px, axisY + labelOffset);
    }
}

/**
 * One vertical column of numeric axis ticks + labels at CSS-pixel `axisX`.
 * `side` selects tick direction (out toward the left or right margin) and
 * the corresponding label alignment. Caller owns `strokeStyle`,
 * `fillStyle` and `font`.
 */
export function drawYTickColumn(
    ctx: Context2D,
    plot: PlotRect,
    ticks: number[],
    axisX: number,
    side: "left" | "right",
    yToPixel: (v: number) => number,
    format: (v: number) => string,
    theme: Theme,
): void {
    const dir = side === "left" ? -1 : 1;
    ctx.textAlign = side === "left" ? "right" : "left";
    ctx.textBaseline = "middle";
    ctx.lineWidth = theme.tickWidth;
    const labelOffset = dir * (theme.tickLength + theme.labelGap);
    for (const tick of ticks) {
        const py = yToPixel(tick);
        if (py < plot.y - 1 || py > plot.y + plot.height + 1) {
            continue;
        }

        ctx.beginPath();
        ctx.moveTo(axisX, py);
        ctx.lineTo(axisX + dir * theme.tickLength, py);
        ctx.stroke();
        ctx.fillText(format(tick), axisX + labelOffset, py);
    }
}

/**
 * The grid positions of one axis and their data-to-pixel mapping.
 */
export interface GridAxis {
    ticks: number[];
    toPixel: (v: number) => number;

    /** Whether zero on this axis is a value, which a date axis's is not. */
    zero: boolean;
}

function crisp(v: number): number {
    return Math.round(v) + 0.5;
}

function tickPixels(axis: GridAxis, lo: number, hi: number): number[] {
    const out: number[] = [];
    for (const tick of axis.ticks) {
        const px = crisp(axis.toPixel(tick));
        if (px >= lo && px <= hi) {
            out.push(px);
        }
    }

    return out;
}

function drawMarks(
    ctx: Context2D,
    xs: number[],
    ys: number[],
    size: number,
): void {
    const arm = size / 2;
    ctx.beginPath();
    for (const x of xs) {
        for (const y of ys) {
            ctx.moveTo(x - arm, y);
            ctx.lineTo(x + arm, y);
            ctx.moveTo(x, y - arm);
            ctx.lineTo(x, y + arm);
        }
    }

    ctx.stroke();
}

function drawZeroLine(
    ctx: Context2D,
    plot: PlotRect,
    axis: GridAxis | null,
    vertical: boolean,
): void {
    if (!axis?.zero) {
        return;
    }

    const lo = vertical ? plot.x : plot.y;
    const hi = lo + (vertical ? plot.width : plot.height);
    const px = crisp(axis.toPixel(0));
    if (!(px > lo && px < hi)) {
        return;
    }

    ctx.beginPath();
    if (vertical) {
        ctx.moveTo(px, plot.y);
        ctx.lineTo(px, plot.y + plot.height);
    } else {
        ctx.moveTo(plot.x, px);
        ctx.lineTo(plot.x + plot.width, px);
    }

    ctx.stroke();
}

/**
 * Paint a plot's gridlines or registration marks, zero line and frame,
 * where a `null` axis has no grid positions.
 */
export function drawGrid(
    ctx: Context2D,
    plot: PlotRect,
    x: GridAxis | null,
    y: GridAxis | null,
    theme: Theme,
): void {
    const right = plot.x + plot.width;
    const bottom = plot.y + plot.height;
    const xs = x ? tickPixels(x, plot.x, right) : [];
    const ys = y ? tickPixels(y, plot.y, bottom) : [];
    ctx.save();
    if (theme.gridlineWidth > 0) {
        ctx.strokeStyle = theme.gridlineColor;
        ctx.lineWidth = theme.gridlineWidth;
        ctx.lineCap = theme.gridlineCap;
        if (theme.gridlineMarks === "cross") {
            drawMarks(ctx, xs, ys, theme.gridlineMarkSize);
        } else {
            ctx.setLineDash(theme.gridlineDash);
            ctx.beginPath();
            for (const px of xs) {
                ctx.moveTo(px, plot.y);
                ctx.lineTo(px, bottom);
            }

            ctx.stroke();
            ctx.beginPath();
            for (const py of ys) {
                ctx.moveTo(plot.x, py);
                ctx.lineTo(right, py);
            }

            ctx.stroke();
            ctx.setLineDash([]);
        }
    }

    if (theme.zeroLineColor && theme.zeroLineWidth > 0) {
        ctx.strokeStyle = theme.zeroLineColor;
        ctx.lineWidth = theme.zeroLineWidth;
        ctx.lineCap = "butt";
        drawZeroLine(ctx, plot, x, true);
        drawZeroLine(ctx, plot, y, false);
    }

    if (theme.plotFrameColor && theme.plotFrameWidth > 0) {
        ctx.strokeStyle = theme.plotFrameColor;
        ctx.lineWidth = theme.plotFrameWidth;
        ctx.strokeRect(
            crisp(plot.x),
            crisp(plot.y),
            Math.round(plot.width),
            Math.round(plot.height),
        );
    }

    ctx.restore();
}
