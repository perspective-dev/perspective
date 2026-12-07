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

import { PlotLayout } from "./plot-layout.ts";
import type { FacetCell } from "./facet-grid.ts";

export interface RidgeStack {
    /** The whole plot, whose Y axis is in ridge rows once {@link pinRidgeRows} runs. */
    outer: PlotLayout;

    /** One overlapping strip per ridge, ridge 0 at the top. */
    cells: FacetCell[];

    /** The distance between adjacent ridge baselines, in CSS pixels. */
    step: number;

    /** How many rows above its own a ridge's strip reaches. */
    overlap: number;
}

export interface RidgeStackOptions {
    cssWidth: number;
    cssHeight: number;
    hasXLabel: boolean;
    hasYLabel: boolean;
    hasLegend: boolean;
    leftExtra: number;
    bottomExtra: number;
    rightExtra: number;
}

/**
 * Lay out one strip `1 + overlap` rows tall per label inside a single plot rect, with the last baseline on the plot bottom.
 */
export function buildRidgeStack(
    labels: string[],
    overlap: number,
    opts: RidgeStackOptions,
): RidgeStack {
    const outer = new PlotLayout(opts.cssWidth, opts.cssHeight, {
        hasXLabel: opts.hasXLabel,
        hasYLabel: opts.hasYLabel,
        hasLegend: opts.hasLegend,
        leftExtra: opts.leftExtra,
        bottomExtra: opts.bottomExtra,
        rightExtra: opts.rightExtra,
    });

    const plot = outer.plotRect;
    const P = labels.length;
    const step = plot.height / Math.max(1, P + overlap);
    const cells: FacetCell[] = [];
    for (let p = 0; p < P; p++) {
        cells.push({
            index: p,
            label: labels[p],
            layout: new PlotLayout(opts.cssWidth, opts.cssHeight, {
                hasXLabel: false,
                hasYLabel: false,
                hasLegend: false,
                leftExtra: 0,
                bottomExtra: 0,
                rightExtra: 0,
                originX: plot.x,
                originY: plot.y + p * step,
                cellWidth: plot.width,
                cellHeight: (1 + overlap) * step,
            }),
            isLeftEdge: true,
            isBottomEdge: p === P - 1,
        });
    }

    return { outer, cells, step, overlap };
}

/**
 * Map the outer layout's Y axis to ridge rows, baseline `p` at coordinate `p`, top to bottom.
 */
export function pinRidgeRows(stack: RidgeStack): void {
    stack.outer.paddedYMin = stack.cells.length - 1;
    stack.outer.paddedYMax = -(1 + stack.overlap);
}

/**
 * The ridges whose strips contain the pixel row `y`, front (lowest) first.
 */
export function ridgesAt(stack: RidgeStack, y: number): number[] {
    const u = (y - stack.outer.plotRect.y) / stack.step;
    const last = Math.min(stack.cells.length - 1, Math.floor(u));
    const first = Math.max(0, Math.ceil(u - 1 - stack.overlap));
    const out: number[] = [];
    for (let p = last; p >= first; p--) {
        out.push(p);
    }

    return out;
}
