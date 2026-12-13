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

import type { SeriesChart } from "./series.ts";
import type { ChartHit } from "../../event-detail.ts";
import {
    BAR_TYPE_BAR,
    BAR_TYPE_AREA,
    readBarRecord,
    type SeriesChartRecord,
    type SeriesInfo,
} from "./series-build.ts";
import {
    uploadBarInstances,
    rebuildGlyphBuffers,
    rightAxisDataToPixel,
    rightAxisWindow,
    layoutForRecord,
} from "./series-render.ts";
import { tooltipStyleOf } from "../../interaction/tooltip-grid.ts";
import { ridgesAt } from "../../layout/ridge-stack.ts";
import type { PlotLayout } from "../../layout/plot-layout.ts";
import {
    nearestPosition,
    positionsInRange,
} from "../../axis/categorical-axis-core.ts";

const POINT_HIT_RADIUS_PX = 10;

/**
 * Unified accessor for the currently hovered glyph. Returns either the
 * real {@link SeriesChartRecord} from `_bars` (bar / stacked-area hits) or the
 * synthetic one stored in `_hoveredSample` (line / scatter / non-stacked
 * area hits), or `null`.
 */
export function getHoveredBar(chart: SeriesChart): SeriesChartRecord | null {
    if (chart._hoveredBarIdx >= 0) {
        return readBarRecord(
            chart._bars,
            chart._hoveredBarIdx,
            chart._splitPrefixes.length,
            chart._samples,
            chart._series.length,
        );
    }

    return chart._hoveredSample;
}

/**
 * Handle mouse-move across all glyph types. Tests glyph runs in reverse
 * paint order so top glyphs win — paint order is the `columns`
 * declaration order (see `_glyphRuns` / `drawGlyphRuns`).
 * Updates `_hoveredBarIdx` or `_hoveredSample` and re-renders on change.
 *
 * Faceted frames first resolve the cell under the cursor: that cell's
 * layout supplies the pixel→data mapping and its index becomes the
 * `splitFilter` — records of other splits share the same band-slot
 * coordinates by construction, so an unfiltered hit-test would match
 * a bar from a different facet. Ridgeline frames test every ridge whose
 * strip contains the cursor, front ridge first.
 */
export function handleBarHover(
    chart: SeriesChart,
    mx: number,
    my: number,
): void {
    if (!chart._lastLayout) {
        return;
    }

    if (chart._ridgeline && chart._facetGrid && chart._ridgeStack) {
        const cells = chart._facetGrid.cells;
        for (const p of ridgesAt(chart._ridgeStack, my)) {
            const hit = hitTestInLayout(chart, cells[p].layout, mx, my, p);
            if (hit && (hit.barIdx >= 0 || hit.sample)) {
                applyHover(chart, hit.barIdx, hit.sample);
                return;
            }
        }

        clearHover(chart);
        return;
    }

    let layout = chart._lastLayout;
    let splitFilter: number | undefined;
    if (chart._facetGrid) {
        const cells = chart._facetGrid.cells;
        let found = -1;
        for (let i = 0; i < cells.length; i++) {
            const p = cells[i].layout.plotRect;
            if (
                mx >= p.x &&
                mx <= p.x + p.width &&
                my >= p.y &&
                my <= p.y + p.height
            ) {
                found = i;
                break;
            }
        }

        if (found < 0) {
            clearHover(chart);
            return;
        }

        layout = cells[found].layout;
        splitFilter = found;
    }

    const hit = hitTestInLayout(chart, layout, mx, my, splitFilter);
    if (!hit) {
        clearHover(chart);
        return;
    }

    applyHover(chart, hit.barIdx, hit.sample);
}

/**
 * Hit-test the glyphs drawn in `layout` at `(mx, my)`, topmost run first, or return `null` when the point lies outside its plot rect.
 */
function hitTestInLayout(
    chart: SeriesChart,
    layout: PlotLayout,
    mx: number,
    my: number,
    splitFilter?: number,
): { barIdx: number; sample: SeriesChartRecord | null } | null {
    const plot = layout.plotRect;

    if (
        mx < plot.x ||
        mx > plot.x + plot.width ||
        my < plot.y ||
        my > plot.y + plot.height
    ) {
        return null;
    }

    // Convert mouse pixels to *logical* (category, value) coordinates.
    // In horizontal mode the plot's X-axis is numeric and Y-axis is the
    // flipped category index, so the raw pixel→data inversion differs.
    const padXMin = layout.paddedXMin;
    const padXMax = layout.paddedXMax;
    const padYMin = layout.paddedYMin;
    const padYMax = layout.paddedYMax;
    let dataX: number;
    let dataYLeft: number;
    let pxPerDataX: number;
    let pxPerDataYLeft: number;
    if (chart._isHorizontal) {
        // paddedY is flipped (catMax, catMin); undo that when inverting so
        // dataYLeft (= logical category axis) grows from top to bottom.
        const valMin = padXMin;
        const valMax = padXMax;
        const catTop = Math.min(padYMin, padYMax);
        const catBot = Math.max(padYMin, padYMax);
        const valAtMouse =
            valMin + ((mx - plot.x) / plot.width) * (valMax - valMin);
        const catAtMouse =
            catTop + ((my - plot.y) / plot.height) * (catBot - catTop);
        dataX = catAtMouse; // logical category → "dataX" in hit-test
        dataYLeft = valAtMouse; // logical value → "dataYLeft" in hit-test
        pxPerDataX = plot.height / (catBot - catTop);
        pxPerDataYLeft = plot.width / (valMax - valMin);
    } else {
        dataX = padXMin + ((mx - plot.x) / plot.width) * (padXMax - padXMin);
        dataYLeft =
            padYMax - ((my - plot.y) / plot.height) * (padYMax - padYMin);
        pxPerDataX = plot.width / (padXMax - padXMin);
        pxPerDataYLeft = plot.height / (padYMax - padYMin);
    }

    // A facet cell the frame resolved on its own carries its own right
    // window (`splitFilter` is the cell index in faceted frames).
    const right =
        chart._hasRightAxis && !chart._isHorizontal
            ? rightAxisWindow(chart, splitFilter)
            : null;
    const dataYRight = right
        ? right.max - ((my - plot.y) / plot.height) * (right.max - right.min)
        : dataYLeft;
    const pxPerDataYRight = right
        ? plot.height / (right.max - right.min)
        : pxPerDataYLeft;

    let nextBarIdx = -1;
    let nextSample: SeriesChartRecord | null = null;

    // Test topmost-first: the REVERSE of the paint order, which is the
    // `columns` declaration order (`_glyphRuns`, ascending `aggIdx` —
    // see `drawGlyphRuns`). A single-run chart passes no `aggRange`,
    // reducing to the legacy whole-type scan.
    const runs = chart._glyphRuns;
    const single = runs.length <= 1;
    for (let r = runs.length - 1; r >= 0; r--) {
        const run = runs[r];
        const aggRange = single
            ? undefined
            : { start: run.aggStart, end: run.aggEnd };
        switch (run.chartType) {
            case "scatter":
            case "line":
                nextSample = hitTestPoints(
                    chart,
                    run.chartType,
                    dataX,
                    dataYLeft,
                    dataYRight,
                    pxPerDataX,
                    pxPerDataYLeft,
                    pxPerDataYRight,
                    splitFilter,
                    aggRange,
                );
                break;
            case "bar":
                nextBarIdx = hitTestBars(
                    chart,
                    dataX,
                    dataYLeft,
                    dataYRight,
                    splitFilter,
                    aggRange,
                );
                break;
            case "area": {
                const areaHit = hitTestAreas(
                    chart,
                    dataX,
                    dataYLeft,
                    dataYRight,
                    splitFilter,
                    aggRange,
                );
                if (areaHit) {
                    if (areaHit.idx >= 0) {
                        nextBarIdx = areaHit.idx;
                    } else {
                        nextSample = areaHit.bar;
                    }
                }

                break;
            }
        }

        if (nextBarIdx >= 0 || nextSample) {
            break;
        }
    }

    return { barIdx: nextBarIdx, sample: nextSample };
}

/**
 * Rect-intersect hit-test over the bar-typed `_bars` records. Returns
 * the record index, or `-1`.
 */
function hitTestBars(
    chart: SeriesChart,
    dataX: number,
    dataYLeft: number,
    dataYRight: number,
    splitFilter?: number,
    aggRange?: { start: number; end: number },
): number {
    if (splitFilter !== undefined) {
        return hitTestBarsInSplit(
            chart,
            dataX,
            dataYLeft,
            dataYRight,
            splitFilter,
            aggRange,
        );
    }

    const bars = chart._bars;
    const ct = bars.chartType;
    const sid = bars.seriesId;
    const xC = bars.xCenter;
    const hw = bars.halfWidth;
    const by0 = bars.y0;
    const by1 = bars.y1;
    const ax = bars.axis;
    const hidden = chart._hiddenSeries;
    const P = Math.max(1, chart._splitPrefixes.length);
    for (let i = 0; i < bars.count; i++) {
        if (ct[i] !== BAR_TYPE_BAR) {
            continue;
        }

        if (hidden.has(sid[i])) {
            continue;
        }

        if (splitFilter !== undefined && sid[i] % P !== splitFilter) {
            continue;
        }

        if (aggRange !== undefined) {
            const aggIdx = Math.floor(sid[i] / P);
            if (aggIdx < aggRange.start || aggIdx > aggRange.end) {
                continue;
            }
        }

        const xc = xC[i];
        const halfW = hw[i];
        if (dataX < xc - halfW || dataX > xc + halfW) {
            continue;
        }

        const dy = ax[i] === 0 ? dataYLeft : dataYRight;
        const y0 = by0[i];
        const y1 = by1[i];
        const lo = y0 < y1 ? y0 : y1;
        const hi = y0 < y1 ? y1 : y0;
        if (dy >= lo && dy <= hi) {
            return i;
        }
    }

    return -1;
}

/**
 * {@link hitTestBars} for one split, reading candidate records through `_slotOf` in the same order as the linear scan.
 */
function hitTestBarsInSplit(
    chart: SeriesChart,
    dataX: number,
    dataYLeft: number,
    dataYRight: number,
    p: number,
    aggRange?: { start: number; end: number },
): number {
    const bars = chart._bars;
    const S = chart._series.length;
    const P = Math.max(1, chart._splitPrefixes.length);
    const slotOf = chart._slotOf;
    const hidden = chart._hiddenSeries;
    const reach = chart._slotReach + 1;
    const [lo, hi] = categoryWindow(chart, dataX - reach, dataX + reach);
    const kStart = aggRange?.start ?? 0;
    const kEnd = aggRange?.end ?? chart._aggregates.length - 1;
    for (let c = lo; c <= hi; c++) {
        for (let k = kStart; k <= kEnd; k++) {
            const seriesId = k * P + p;
            const i = slotOf[c * S + seriesId];
            if (
                i < 0 ||
                bars.chartType[i] !== BAR_TYPE_BAR ||
                hidden.has(seriesId)
            ) {
                continue;
            }

            const xc = bars.xCenter[i];
            const halfW = bars.halfWidth[i];
            if (dataX < xc - halfW || dataX > xc + halfW) {
                continue;
            }

            const dy = bars.axis[i] === 0 ? dataYLeft : dataYRight;
            const y0 = bars.y0[i];
            const y1 = bars.y1[i];
            if (dy >= (y0 < y1 ? y0 : y1) && dy <= (y0 < y1 ? y1 : y0)) {
                return i;
            }
        }
    }

    return -1;
}

/**
 * The inclusive category-index range whose positions may fall in `[lo, hi]`; numeric axes may be unsorted, so they return every category.
 */
function categoryWindow(
    chart: SeriesChart,
    lo: number,
    hi: number,
): [number, number] {
    const N = chart._numCategories;
    const positions = chart._categoryPositions;
    if (!positions) {
        return [Math.max(0, Math.floor(lo)), Math.min(N - 1, Math.ceil(hi))];
    }

    return chart._categoryAxisMode === "category"
        ? positionsInRange(positions, N, lo, hi)
        : [0, N - 1];
}

/**
 * The category nearest `dataX` that an area hover can land on, with its axis coordinate, or `null`.
 */
function areaHoverCategory(
    chart: SeriesChart,
    dataX: number,
): { cat: number; catX: number } | null {
    const N = chart._numCategories;
    const positions = chart._categoryPositions;
    if (chart._categoryAxisMode === "numeric" && positions) {
        let cat = -1;
        let best = Infinity;
        for (let c = 0; c < N; c++) {
            const d = Math.abs(positions[c] - dataX);
            if (d < best) {
                best = d;
                cat = c;
            }
        }

        return cat < 0 ? null : { cat, catX: positions[cat] };
    }

    const grouped = chart._categoryAxisMode === "category" ? positions : null;
    const cat = grouped
        ? nearestPosition(grouped, N, dataX)
        : Math.round(dataX);
    if (cat < 0 || cat >= N) {
        return null;
    }

    const catX = grouped ? grouped[cat] : cat;
    return Math.abs(dataX - catX) > 0.5 ? null : { cat, catX };
}

function hitTestPoints(
    chart: SeriesChart,
    chartType: "scatter" | "line",
    dataX: number,
    dataYLeft: number,
    dataYRight: number,
    pxPerDataX: number,
    pxPerDataYLeft: number,
    pxPerDataYRight: number,
    splitFilter?: number,
    aggRange?: { start: number; end: number },
): SeriesChartRecord | null {
    const N = chart._numCategories;
    const S = chart._series.length;
    if (N === 0 || S === 0) {
        return null;
    }

    const samples = chart._samples;
    const valid = chart._sampleValid;

    const rSq = POINT_HIT_RADIUS_PX * POINT_HIT_RADIUS_PX;
    let bestDistSq = rSq;
    let best: SeriesChartRecord | null = null;

    const positions = chart._categoryPositions;
    const radiusData = POINT_HIT_RADIUS_PX / pxPerDataX;
    let catMin: number;
    let catMax: number;
    if (!positions) {
        catMin = Math.max(0, Math.floor(dataX - radiusData));
        catMax = Math.min(N - 1, Math.ceil(dataX + radiusData));
    } else if (chart._categoryAxisMode === "category") {
        [catMin, catMax] = positionsInRange(
            positions,
            N,
            dataX - radiusData,
            dataX + radiusData,
        );
    } else {
        catMin = 0;
        catMax = N - 1;
    }

    for (const s of seriesInScope(chart, splitFilter, aggRange)) {
        if (s.chartType !== chartType) {
            continue;
        }

        if (chart._hiddenSeries.has(s.seriesId)) {
            continue;
        }

        const dataY = s.axis === 1 ? dataYRight : dataYLeft;
        const pyPerData = s.axis === 1 ? pxPerDataYRight : pxPerDataYLeft;

        for (let c = catMin; c <= catMax; c++) {
            const idx = c * S + s.seriesId;
            if (!((valid[idx >> 3] >> (idx & 7)) & 1)) {
                continue;
            }

            const v = samples[idx];
            const x = positions ? positions[c] : c;
            const dx = (x - dataX) * pxPerDataX;
            const dy = (v - dataY) * pyPerData;
            const distSq = dx * dx + dy * dy;
            if (distSq < bestDistSq) {
                bestDistSq = distSq;
                best = {
                    catIdx: c,
                    aggIdx: s.aggIdx,
                    splitIdx: s.splitIdx,
                    seriesId: s.seriesId,
                    xCenter: x,
                    halfWidth: 0,
                    y0: 0,
                    y1: v,
                    value: v,
                    axis: s.axis,

                    // Tag as bar so the tooltip renderer treats it like one.
                    chartType: "bar",
                };
            }
        }
    }

    return best;
}

function hitTestAreas(
    chart: SeriesChart,
    dataX: number,
    dataYLeft: number,
    dataYRight: number,
    splitFilter?: number,
    aggRange?: { start: number; end: number },
): { idx: number; bar: SeriesChartRecord | null } | null {
    const near = areaHoverCategory(chart, dataX);
    if (!near) {
        return null;
    }

    const { cat, catX } = near;
    const S = chart._series.length;
    const samples = chart._samples;
    const valid = chart._sampleValid;
    if (splitFilter !== undefined) {
        const P = Math.max(1, chart._splitPrefixes.length);
        const kEnd = aggRange?.end ?? chart._aggregates.length - 1;
        for (let k = aggRange?.start ?? 0; k <= kEnd; k++) {
            const seriesId = k * P + splitFilter;
            const i = chart._slotOf[cat * S + seriesId];
            if (
                i < 0 ||
                chart._bars.chartType[i] !== BAR_TYPE_AREA ||
                chart._hiddenSeries.has(seriesId) ||
                !isRealCell(chart, cat, seriesId)
            ) {
                continue;
            }

            const dy = chart._bars.axis[i] === 0 ? dataYLeft : dataYRight;
            const y0 = chart._bars.y0[i];
            const y1 = chart._bars.y1[i];
            if (dy >= Math.min(y0, y1) && dy <= Math.max(y0, y1)) {
                return { idx: i, bar: null };
            }
        }
    } else {
        const hit = hitTestAreaRecords(
            chart,
            cat,
            dataYLeft,
            dataYRight,
            aggRange,
        );
        if (hit >= 0) {
            return { idx: hit, bar: null };
        }
    }

    for (const s of seriesInScope(chart, splitFilter, aggRange)) {
        if (s.chartType !== "area" || s.stack) {
            continue;
        }

        if (chart._hiddenSeries.has(s.seriesId)) {
            continue;
        }

        const idx = cat * S + s.seriesId;
        if (!((valid[idx >> 3] >> (idx & 7)) & 1)) {
            continue;
        }

        const v = samples[idx];
        const dy = s.axis === 1 ? dataYRight : dataYLeft;
        const lo = Math.min(0, v);
        const hi = Math.max(0, v);
        if (dy >= lo && dy <= hi) {
            return {
                idx: -1,
                bar: {
                    catIdx: cat,
                    aggIdx: s.aggIdx,
                    splitIdx: s.splitIdx,
                    seriesId: s.seriesId,
                    xCenter: catX,
                    halfWidth: 0.5,
                    y0: 0,
                    y1: v,
                    value: v,
                    axis: s.axis,
                    chartType: "area",
                },
            };
        }
    }

    return null;
}

/**
 * The series a hover test visits, in `seriesId` order: one split's run when `splitFilter` is set, otherwise every series in the run.
 */
function* seriesInScope(
    chart: SeriesChart,
    splitFilter?: number,
    aggRange?: { start: number; end: number },
): Generator<SeriesInfo> {
    if (splitFilter !== undefined) {
        const P = Math.max(1, chart._splitPrefixes.length);
        const kEnd = aggRange?.end ?? chart._aggregates.length - 1;
        for (let k = aggRange?.start ?? 0; k <= kEnd; k++) {
            const s = chart._series[k * P + splitFilter];
            if (s) {
                yield s;
            }
        }

        return;
    }

    for (const s of chart._series) {
        if (
            aggRange === undefined ||
            (s.aggIdx >= aggRange.start && s.aggIdx <= aggRange.end)
        ) {
            yield s;
        }
    }
}

/**
 * The first stacked area record at `cat` that contains the pointer, scanning `_bars` in storage order, or `-1`.
 */
function hitTestAreaRecords(
    chart: SeriesChart,
    cat: number,
    dataYLeft: number,
    dataYRight: number,
    aggRange?: { start: number; end: number },
): number {
    const bars = chart._bars;
    const ct = bars.chartType;
    const ci = bars.catIdx;
    const sid = bars.seriesId;
    const ax = bars.axis;
    const by0 = bars.y0;
    const by1 = bars.y1;
    const P = chart._splitPrefixes.length;
    for (let i = 0; i < bars.count; i++) {
        if (ct[i] !== BAR_TYPE_AREA) {
            continue;
        }

        if (ci[i] !== cat) {
            continue;
        }

        if (
            chart._hiddenSeries.has(sid[i]) ||
            !isRealCell(chart, cat, sid[i])
        ) {
            continue;
        }

        if (aggRange !== undefined) {
            const aggIdx = Math.floor(sid[i] / Math.max(1, P));
            if (aggIdx < aggRange.start || aggIdx > aggRange.end) {
                continue;
            }
        }

        const dy = ax[i] === 0 ? dataYLeft : dataYRight;
        const y0 = by0[i];
        const y1 = by1[i];
        const lo = y0 < y1 ? y0 : y1;
        const hi = y0 < y1 ? y1 : y0;
        if (dy >= lo && dy <= hi) {
            return i;
        }
    }

    return -1;
}

/**
 * Whether the sample at `(cat, seriesId)` came from the data, not from bridging or zero-filling a null.
 */
function isRealCell(
    chart: SeriesChart,
    cat: number,
    seriesId: number,
): boolean {
    const idx = cat * chart._series.length + seriesId;
    return ((chart._sampleValid[idx >> 3] >> (idx & 7)) & 1) === 1;
}

function clearHover(chart: SeriesChart): void {
    if (chart._hoveredBarIdx !== -1 || chart._hoveredSample !== null) {
        chart._hoveredBarIdx = -1;
        chart._hoveredSample = null;
        if (chart._glManager) {
            chart.requestRender(chart._glManager);
        }
    }
}

function applyHover(
    chart: SeriesChart,
    nextBarIdx: number,
    nextSample: SeriesChartRecord | null,
): void {
    const sameBar = chart._hoveredBarIdx === nextBarIdx;
    const sameSample =
        (chart._hoveredSample?.seriesId ?? -1) ===
            (nextSample?.seriesId ?? -1) &&
        (chart._hoveredSample?.catIdx ?? -1) === (nextSample?.catIdx ?? -1);
    if (sameBar && sameSample) {
        return;
    }

    chart._hoveredBarIdx = nextBarIdx;
    chart._hoveredSample = nextSample;
    if (chart._glManager) {
        chart.requestRender(chart._glManager);
    }
}

/**
 * Handle a click on the legend area. Returns true when the click hit a
 * legend entry (the caller should then treat the event as consumed).
 *
 * An entry may own several series (facet-grid mode groups the legend
 * by aggregate): the toggle is all-or-nothing — any visible member
 * hides the whole group, a fully-hidden group shows every member.
 */
export function handleBarLegendClick(
    chart: SeriesChart,
    mx: number,
    my: number,
): boolean {
    if (chart._legendRects.length === 0) {
        return false;
    }

    for (const entry of chart._legendRects) {
        const r = entry.rect;
        if (
            mx >= r.x &&
            mx <= r.x + r.width &&
            my >= r.y &&
            my <= r.y + r.height
        ) {
            const anyVisible = entry.seriesIds.some(
                (sid) => !chart._hiddenSeries.has(sid),
            );
            for (const sid of entry.seriesIds) {
                if (anyVisible) {
                    chart._hiddenSeries.add(sid);
                } else {
                    chart._hiddenSeries.delete(sid);
                }
            }

            // Hidden-series change affects which bars contribute to
            // the auto-fit extent and which scatter / line points are
            // uploaded. Bars rebuild via `uploadBarInstances` (it
            // filters hidden). Scatter and line rebuild because their
            // bulk-packed per-axis buffers need to drop hidden points
            // — the line glyph used to skip rebuilds (per-series
            // buffers + draw-path filter), but with the bulk pack the
            // hidden filter must apply at upload time. Area still
            // uses per-series buffers; its draw path skips hidden.
            // The per-category extent buckets (`_catExtents`) are
            // also invalidated — they hold a pointer to the hidden
            // set used at build time and rebuild on next read.
            chart._autoFitCache = null;
            chart._facetAutoFitCaches.length = 0;
            chart._legendCacheValid = false;
            chart._catExtentsHidden = null;
            if (chart._glManager) {
                uploadBarInstances(chart, chart._glManager);
                rebuildGlyphBuffers(chart, chart._glManager);
                chart.requestRender(chart._glManager);
            }

            return true;
        }
    }

    return false;
}

/**
 * Build the per-bar tooltip content lines.
 */
export function buildBarTooltipLines(
    chart: SeriesChart,
    b: SeriesChartRecord,
): string[][] {
    const grid: string[][] = [];
    const s = chart._series[b.seriesId];
    const categoryPath = formatBarCategoryPath(chart, b.catIdx);
    if (categoryPath) {
        grid.push([categoryPath]);
    }

    const yFmt = chart.getColumnFormatter(s.aggName, "value");
    grid.push([s.aggName, yFmt(b.value)]);
    const last = chart._lastGroupBySplit;
    const entry = last?.prefixes.get(s.splitKey);
    if (last && entry) {
        grid.push([
            chart._groupBy[chart._groupBy.length - 1],
            last.values[entry.value],
        ]);

        if (entry.facet !== "") {
            grid.push(["Split", entry.facet]);
        }
    } else if (s.splitKey) {
        grid.push(["Split", s.splitKey]);
    }

    if (b.y0 !== 0) {
        grid.push(["Base", yFmt(b.y0)]);
        grid.push(["Top", yFmt(b.y1)]);
    }

    return grid;
}

/**
 * Format the hierarchical path label for a given category index. Used by
 * the tooltip — the axis uses per-level text directly instead.
 */
export function formatBarCategoryPath(
    chart: SeriesChart,
    catIdx: number,
): string {
    if (chart._categoryAxisMode === "numeric" && chart._categoryPositions) {
        const v = chart._categoryPositions[catIdx];
        if (v == null) {
            return "";
        }

        const xColumn = chart._groupBy[0];
        return chart.getColumnFormatter(xColumn, "value")(v);
    }

    if (chart._rowPaths.length === 0) {
        return "";
    }

    const parts: string[] = [];
    for (const rp of chart._rowPaths) {
        const s = rp.labels[catIdx];
        if (s != null && s !== "") {
            parts.push(s);
        }
    }

    return parts.join(" / ");
}

export function showBarPinnedTooltip(
    chart: SeriesChart,
    barIdx: number,
    hit?: ChartHit,
): void {
    if (barIdx < 0 || barIdx >= chart._bars.count) {
        return;
    }

    chart._pinnedBarIdx = barIdx;
    pinTooltip(
        chart,
        readBarRecord(
            chart._bars,
            barIdx,
            chart._splitPrefixes.length,
            chart._samples,
            chart._series.length,
        ),
        hit,
    );
}

/**
 * Pin a tooltip against a synthetic BarRecord (scatter/line/area hit).
 */
export function showBarPinnedTooltipForSample(
    chart: SeriesChart,
    bar: SeriesChartRecord,
    hit?: ChartHit,
): void {
    chart._pinnedBarIdx = -1;
    pinTooltip(chart, bar, hit);
}

/** The build-independent identity of a record: its category values and its series' names. */
export interface PinnedRecordKey {
    category: (string | number | null)[];
    aggName: string;
    splitKey: string;
}

function categoryValues(
    chart: SeriesChart,
    catIdx: number,
): (string | number | null)[] {
    return chart._categoryAxisMode === "numeric" && chart._categoryPositions
        ? [chart._categoryPositions[catIdx] ?? null]
        : chart._rowPaths.map((level) => level.labels[catIdx] ?? null);
}

function recordKey(
    chart: SeriesChart,
    rec: SeriesChartRecord,
): PinnedRecordKey | null {
    const series = chart._series[rec.seriesId];
    if (!series) {
        return null;
    }

    return {
        category: categoryValues(chart, rec.catIdx),
        aggName: series.aggName,
        splitKey: series.splitKey,
    };
}

/**
 * The record `key` identifies in the current build, as a bar index when it
 * is a bar and a synthetic record when it is a line or scatter sample, or
 * `null` when the build no longer holds it.
 */
export function findPinnedRecord(
    chart: SeriesChart,
    key: PinnedRecordKey,
): { barIdx: number; rec: SeriesChartRecord } | null {
    const series = chart._series.find(
        (s) => s.aggName === key.aggName && s.splitKey === key.splitKey,
    );

    if (!series) {
        return null;
    }

    let catIdx = -1;
    for (let c = 0; c < chart._numCategories; c++) {
        const values = categoryValues(chart, c);
        if (
            values.length === key.category.length &&
            values.every((v, i) => v === key.category[i])
        ) {
            catIdx = c;
            break;
        }
    }

    if (catIdx < 0) {
        return null;
    }

    const bars = chart._bars;
    for (let i = 0; i < bars.count; i++) {
        if (bars.catIdx[i] === catIdx && bars.seriesId[i] === series.seriesId) {
            return {
                barIdx: i,
                rec: readBarRecord(
                    bars,
                    i,
                    chart._splitPrefixes.length,
                    chart._samples,
                    chart._series.length,
                ),
            };
        }
    }

    const S = chart._series.length;
    const idx = catIdx * S + series.seriesId;
    if (!((chart._sampleValid[idx >> 3] >> (idx & 7)) & 1)) {
        return null;
    }

    const grouped =
        chart._categoryAxisMode === "category"
            ? chart._categoryPositions
            : null;
    const v = chart._samples[idx];
    return {
        barIdx: -1,
        rec: {
            catIdx,
            aggIdx: series.aggIdx,
            splitIdx: series.splitIdx,
            seriesId: series.seriesId,
            xCenter: grouped ? grouped[catIdx] : catIdx,
            halfWidth: 0.5,
            y0: 0,
            y1: v,
            value: v,
            axis: series.axis,
            chartType: "area",
        },
    };
}

function pinTooltip(
    chart: SeriesChart,
    b: SeriesChartRecord,
    hit?: ChartHit,
): void {
    chart._pinnedKey = recordKey(chart, b);
    if (!chart._lastLayout) {
        return;
    }

    // Faceted frames anchor in the record's own cell.
    const layout = layoutForRecord(chart, b);
    if (!layout) {
        return;
    }

    // Anchor at the bar midpoint for bar glyphs (tooltip reads against
    // the body); at the point itself (`y1`) for line / scatter / area.
    const glyph = chart._series[b.seriesId]?.chartType ?? "bar";
    const anchorV = glyph === "bar" ? (b.y0 + b.y1) / 2 : b.y1;
    const pos =
        b.axis === 0
            ? chart._isHorizontal
                ? layout.dataToPixel(anchorV, b.xCenter)
                : layout.dataToPixel(b.xCenter, anchorV)
            : rightAxisDataToPixel(
                  chart,
                  b.xCenter,
                  anchorV,
                  layout,
                  b.splitIdx,
              );

    const grid = buildBarTooltipLines(chart, b);
    if (grid.length === 0) {
        return;
    }

    chart._tooltip.pin(
        grid,
        pos,
        layout,
        tooltipStyleOf(chart._pluginConfig),
        hit,
    );

    chart._hoveredBarIdx = -1;
    chart._hoveredSample = null;
    if (chart._glManager) {
        chart.requestRender(chart._glManager);
    }
}

export function dismissBarPinnedTooltip(chart: SeriesChart): void {
    chart._tooltip.dismiss();
    chart._pinnedBarIdx = -1;
    chart._pinnedKey = null;
}
