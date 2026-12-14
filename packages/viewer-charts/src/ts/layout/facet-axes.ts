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

/**
 * A 2D data-space window in CANVAS orientation (`x` runs along the
 * bottom edge, `y` up the left edge), before the projection's cosmetic
 * padding.
 */
export interface FacetDomain {
    xMin: number;
    xMax: number;
    yMin: number;
    yMax: number;
}

/**
 * What one facet cell was drawn with on the last full frame, when the
 * frame resolved its axes per cell (`facet_axis_mode` other than
 * `"shared"`, or independent facet zoom). Chrome-only repaints and the
 * axis hover indicators read it back instead of the chart's single
 * `_last*Domain` / `_last*Ticks` fields, which describe the shared
 * axes only.
 */
export interface FacetFrame extends FacetDomain {
    /** Tick values along the canvas X axis; `null` on a categorical side. */
    xTicks: number[] | null;

    /** Tick values along the canvas Y axis; `null` on a categorical side. */
    yTicks: number[] | null;

    /**
     * Padded secondary (right) value-axis window of this cell, set only
     * when the chart has one.
     */
    rightMin?: number;
    rightMax?: number;
}

/**
 * Running `[min, max]` per facet for one data channel — the per-cell
 * counterpart of a chart's global extent. An untouched slot keeps the
 * seed it was reset with (`[Infinity, -Infinity]` by default), which
 * {@link isUsableRange} rejects.
 */
export class FacetRanges {
    min = new Float64Array(0);
    max = new Float64Array(0);
    count = 0;

    /**
     * Size the store for `count` facets and seed every slot. Reuses the
     * backing arrays when they are already large enough.
     */
    reset(count: number, seedMin = Infinity, seedMax = -Infinity): void {
        if (this.min.length < count) {
            this.min = new Float64Array(count);
            this.max = new Float64Array(count);
        }

        this.count = count;
        for (let i = 0; i < count; i++) {
            this.min[i] = seedMin;
            this.max[i] = seedMax;
        }
    }

    /**
     * Grow facet `i` to enclose `[lo, hi]`. Out-of-range facets and an
     * inverted (untouched) input are ignored.
     */
    widen(i: number, lo: number, hi: number): void {
        if (i < 0 || i >= this.count) {
            return;
        }

        if (lo < this.min[i]) {
            this.min[i] = lo;
        }

        if (hi > this.max[i]) {
            this.max[i] = hi;
        }
    }
}

/**
 * Whether `[min, max]` can drive an axis on its own: finite and wider
 * than a point. An empty facet (never widened) and a facet holding a
 * single value both fail, and take the shared extent instead — a
 * zero-width window has no tick step and no meaningful scale.
 */
export function isUsableRange(min: number, max: number): boolean {
    return isFinite(min) && isFinite(max) && max > min;
}

/**
 * The base (unzoomed) window of one facet cell: per axis, the cell's
 * own extent when that axis is independent and the extent is usable,
 * else the shared one. Returns `shared` itself when nothing differs, so
 * the shared path allocates nothing.
 */
export function resolveFacetBase(
    independentX: boolean,
    independentY: boolean,
    ownXMin: number,
    ownXMax: number,
    ownYMin: number,
    ownYMax: number,
    shared: FacetDomain,
): FacetDomain {
    const ownX = independentX && isUsableRange(ownXMin, ownXMax);
    const ownY = independentY && isUsableRange(ownYMin, ownYMax);
    if (!ownX && !ownY) {
        return shared;
    }

    return {
        xMin: ownX ? ownXMin : shared.xMin,
        xMax: ownX ? ownXMax : shared.xMax,
        yMin: ownY ? ownYMin : shared.yMin,
        yMax: ownY ? ownYMax : shared.yMax,
    };
}

/**
 * The category-axis window framing one facet's own data on a band
 * chart: from its first to its last category carrying data, widened by
 * half a band on each side so the outer glyphs are not cut.
 *
 * `spans` holds `[first, last]` category indices per facet (`-1` for a
 * facet with no data); `positions` maps a category index to its axis
 * coordinate (the index itself when absent). Returns `null` when the
 * facet has no usable span — the caller keeps the shared window.
 */
export function facetCategoryWindow(
    spans: Int32Array | null,
    idx: number,
    positions: ArrayLike<number> | null | undefined,
    halfBand: number,
): { min: number; max: number } | null {
    if (!spans || idx < 0 || 2 * idx + 1 >= spans.length) {
        return null;
    }

    const first = spans[2 * idx];
    const last = spans[2 * idx + 1];
    if (first < 0 || last < first) {
        return null;
    }

    const a = positions ? positions[first] : first;
    const b = positions ? positions[last] : last;
    const min = (a < b ? a : b) - halfBand;
    const max = (a < b ? b : a) + halfBand;
    return isUsableRange(min, max) ? { min, max } : null;
}
