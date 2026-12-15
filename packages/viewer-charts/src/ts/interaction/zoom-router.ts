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

import type { FacetDomain } from "../layout/facet-axes.ts";
import type { PlotLayout } from "../layout/plot-layout.ts";
import { MAX_ZOOM, MIN_ZOOM, type ZoomController } from "./zoom-controller.ts";

const WHEEL_ZOOM_BASE = 1.1;
const WHEEL_ZOOM_STEP = 100;

/**
 * Resolver that maps a cursor position to `{ controller, layout }` —
 * returns `null` when the cursor is not inside any facet. In
 * independent-zoom mode the facet under the cursor owns its events; in
 * shared-zoom mode the resolver always returns the same controller for
 * every plot rect in the grid.
 */
export interface ZoomTarget {
    controller: ZoomController;
    layout: PlotLayout;

    /**
     * The base (unzoomed) domain of the facet cell under the cursor,
     * when the chart resolved that cell against its own base rather
     * than the controller's (`facet_axis_mode` other than `"shared"`,
     * or independent facet zoom). The gesture math then runs against
     * this base, so the data point under the cursor stays put in the
     * cell being zoomed. Unset → the controller's own base.
     */
    base?: FacetDomain;
}

/**
 * The window `target` currently shows: its cell's base under the
 * controller's zoom state, or the controller's own visible domain.
 */
function targetDomain(target: ZoomTarget): FacetDomain {
    return target.base
        ? target.controller.visibleDomainFor(
              target.base,
              target.layout.plotRect,
          )
        : target.controller.getVisibleDomain();
}

/**
 * The wheel delta which {@link applyWheel} zooms by `factor`.
 */
export function wheelDelta(factor: number): number {
    return (-WHEEL_ZOOM_STEP * Math.log(factor)) / Math.log(WHEEL_ZOOM_BASE);
}

/**
 * Apply a wheel-zoom delta to the resolved target. The worker
 * dispatches interaction events forwarded from the host's
 * `RawEventForwarder` and calls this directly.
 */
export function applyWheel(
    target: ZoomTarget,
    mouseX: number,
    mouseY: number,
    deltaY: number,
): void {
    const { controller, layout, base } = target;
    const plot = layout.plotRect;

    const domain = targetDomain(target);
    const dataX =
        domain.xMin +
        ((mouseX - plot.x) / plot.width) * (domain.xMax - domain.xMin);
    const dataY =
        domain.yMax -
        ((mouseY - plot.y) / plot.height) * (domain.yMax - domain.yMin);

    const factor = Math.pow(WHEEL_ZOOM_BASE, -deltaY / WHEEL_ZOOM_STEP);
    const locked = controller.lockedAxis;
    if (locked !== "x") {
        controller.scaleX = Math.max(
            MIN_ZOOM,
            Math.min(MAX_ZOOM, controller.scaleX * factor),
        );
    }

    if (locked !== "y") {
        controller.scaleY = Math.max(
            MIN_ZOOM,
            Math.min(MAX_ZOOM, controller.scaleY * factor),
        );
    }

    const newDomain = targetDomain(target);
    const newDataX =
        newDomain.xMin +
        ((mouseX - plot.x) / plot.width) * (newDomain.xMax - newDomain.xMin);
    const newDataY =
        newDomain.yMax -
        ((mouseY - plot.y) / plot.height) * (newDomain.yMax - newDomain.yMin);

    const bxRange = base ? base.xMax - base.xMin : controller.baseXRange;
    const byRange = base ? base.yMax - base.yMin : controller.baseYRange;
    if (locked !== "x" && bxRange > 0) {
        controller.normTranslateX += (dataX - newDataX) / bxRange;
    }

    if (locked !== "y" && byRange > 0) {
        controller.normTranslateY += (dataY - newDataY) / byRange;
    }
}

/**
 * Apply a drag-pan delta to the resolved target. Exported for the
 * same reason as {@link applyWheel}: worker-mode interaction
 * dispatch reuses the math without owning DOM listeners.
 */
export function applyPan(target: ZoomTarget, dx: number, dy: number): void {
    const { controller, layout, base } = target;
    const domain = targetDomain(target);
    const plot = layout.plotRect;
    const dataPerPixelX = (domain.xMax - domain.xMin) / plot.width;
    const dataPerPixelY = (domain.yMax - domain.yMin) / plot.height;

    const locked = controller.lockedAxis;
    const bxRange = base ? base.xMax - base.xMin : controller.baseXRange;
    const byRange = base ? base.yMax - base.yMin : controller.baseYRange;
    if (locked !== "x" && bxRange > 0) {
        controller.normTranslateX -= (dx * dataPerPixelX) / bxRange;
    }

    if (locked !== "y" && byRange > 0) {
        controller.normTranslateY += (dy * dataPerPixelY) / byRange;
    }
}
