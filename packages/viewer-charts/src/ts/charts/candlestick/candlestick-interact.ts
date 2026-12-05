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

import type { CandlestickChart } from "./candlestick.ts";
import {
    layoutForCandle,
    renderCandlestickChromeOverlay,
} from "./candlestick-render.ts";
import { tooltipStyleOf } from "../../interaction/tooltip-grid.ts";

/**
 * Pixels of horizontal slack around the wick centerline so narrow
 * bodies with tall wicks stay clickable.
 */
const WICK_TOLERANCE_PX = 3;

const BOX_TOOLTIP_ROWS = [
    ["High", "high"],
    ["Q3", "close"],
    ["Median", "mid"],
    ["Q1", "open"],
    ["Low", "low"],
] as const;

/**
 * Find the leftmost candle index whose `xCenter` is `>= target`. Bars
 * are appended in (split, cat) order; within a split `xCenter` is
 * monotonically increasing, but across splits it interleaves at the
 * same catIdx. The hit-test still only needs the first candidate at or
 * after `target` — subsequent split records share the same catIdx and
 * are visited until xCenter exceeds `target + halfWidth`, so a plain
 * binary search on `xCenter` ordered as written suffices when
 * splits=1; for multi-split we fall back to a linear scan from the
 * lower bound found.
 */
function lowerBoundXCenter(
    xC: Float64Array,
    first: number,
    end: number,
    target: number,
): number {
    let lo = first;
    let hi = end;
    while (lo < hi) {
        const mid = (lo + hi) >>> 1;
        if (xC[mid] < target) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }

    return lo;
}

export function handleCandlestickHover(
    chart: CandlestickChart,
    mx: number,
    my: number,
): void {
    if (chart._tooltip.isPinned) {
        return;
    }

    let layout = chart._lastLayout;
    if (!layout) {
        return;
    }

    const candles = chart._candles;
    if (candles.count === 0) {
        if (chart._hoveredIdx !== -1) {
            chart._hoveredIdx = -1;
            renderCandlestickChromeOverlay(chart);
        }

        return;
    }

    let first = 0;
    let end = candles.count;
    if (chart._facetGrid) {
        const split = chart._facetGrid.cells.findIndex((cell) => {
            const rect = cell.layout.plotRect;
            return (
                mx >= rect.x &&
                mx <= rect.x + rect.width &&
                my >= rect.y &&
                my <= rect.y + rect.height
            );
        });

        if (split >= 0) {
            layout = chart._facetGrid.cells[split].layout;
            first = chart._splitOffsets[split];
            end = chart._splitOffsets[split + 1];
        }
    }

    // Convert mouse → data once; from then on hit-tests are in data
    // space, eliminating ~5 `dataToPixel` calls per candidate that the
    // legacy implementation performed.
    const plot = layout.plotRect;
    const padXMin = layout.paddedXMin;
    const padXMax = layout.paddedXMax;
    const padYMin = layout.paddedYMin;
    const padYMax = layout.paddedYMax;
    if (
        mx < plot.x ||
        mx > plot.x + plot.width ||
        my < plot.y ||
        my > plot.y + plot.height
    ) {
        if (chart._hoveredIdx !== -1) {
            chart._hoveredIdx = -1;
            renderCandlestickChromeOverlay(chart);
        }

        return;
    }

    const dataX = padXMin + ((mx - plot.x) / plot.width) * (padXMax - padXMin);
    const dataY = padYMax - ((my - plot.y) / plot.height) * (padYMax - padYMin);
    const pxPerDataX = plot.width / (padXMax - padXMin);
    const wickToleranceData = WICK_TOLERANCE_PX / pxPerDataX;
    const midToleranceData =
        (WICK_TOLERANCE_PX * (padYMax - padYMin)) / plot.height;
    const mid = chart._slots.mid >= 0 ? candles.mid : null;

    const xC = candles.xCenter;
    const hw = candles.halfWidth;
    const open = candles.open;
    const close = candles.close;
    const high = candles.high;
    const low = candles.low;

    // Estimate a generous halfWidth bound so the binary-search visible
    // slice covers any candle whose body could overlap `dataX`. The
    // halfWidth is uniform per build; conservatively read from the
    // first record (or fall back to a small constant).
    const maxHalfWidth = candles.count > 0 ? hw[0] : 0;
    const tol = Math.max(maxHalfWidth, wickToleranceData);

    // Binary-search to a small slice [lo, hi) covering candidates whose
    // xCenter falls within ±tol of dataX. Candles outside this window
    // can't possibly be hit; the linear scan that follows is bounded by
    // (split count × overlap), not the full candle count.
    const lo = lowerBoundXCenter(xC, first, end, dataX - tol);
    const hi = lowerBoundXCenter(xC, first, end, dataX + tol + 1e-12);

    // Walk the slice in reverse so the most-recently-added (frontmost)
    // candle wins ties — matches legacy behavior.
    let hit = -1;
    for (let i = hi - 1; i >= lo; i--) {
        const xc = xC[i];
        const halfW = hw[i];
        const xWithinBody = dataX >= xc - halfW && dataX <= xc + halfW;
        const xWithinWick = Math.abs(dataX - xc) <= wickToleranceData;
        if (!xWithinBody && !xWithinWick) {
            continue;
        }

        const o = open[i];
        const c = close[i];
        const bodyLow = o < c ? o : c;
        const bodyHigh = o < c ? c : o;
        const insideBody = xWithinBody && dataY >= bodyLow && dataY <= bodyHigh;
        const insideWick = dataY >= low[i] && dataY <= high[i];
        const onMid =
            mid !== null &&
            xWithinBody &&
            Math.abs(dataY - mid[i]) <= midToleranceData;
        if (insideBody || insideWick || onMid) {
            hit = i;
            break;
        }
    }

    if (hit !== chart._hoveredIdx) {
        chart._hoveredIdx = hit;
        renderCandlestickChromeOverlay(chart);
    }
}

export function showCandlestickPinnedTooltip(
    chart: CandlestickChart,
    idx: number,
): void {
    chart._tooltip.dismiss();
    chart._pinnedIdx = idx;

    const candles = chart._candles;
    const layout =
        idx >= 0 && idx < candles.count ? layoutForCandle(chart, idx) : null;
    if (!layout) {
        return;
    }

    const grid = buildCandlestickTooltipLines(chart, idx);
    if (grid.length === 0) {
        return;
    }

    const xCenter = candles.xCenter[idx];
    const yMid = (candles.high[idx] + candles.low[idx]) / 2;
    const pos = layout.dataToPixel(xCenter, yMid);
    const cssWidth = layout.cssWidth;
    const cssHeight = layout.cssHeight;

    chart._tooltip.pin(
        grid,
        pos,
        { cssWidth, cssHeight },
        tooltipStyleOf(chart._pluginConfig),
    );

    chart._hoveredIdx = -1;
    renderCandlestickChromeOverlay(chart);
}

export function dismissCandlestickPinnedTooltip(chart: CandlestickChart): void {
    chart._tooltip.dismiss();
    chart._pinnedIdx = -1;
}

export function buildCandlestickTooltipLines(
    chart: CandlestickChart,
    idx: number,
): string[][] {
    const grid: string[][] = [];
    const candles = chart._candles;
    if (idx < 0 || idx >= candles.count) {
        return grid;
    }

    const catIdx = candles.catIdx[idx];
    const splitIdx = candles.splitIdx[idx];
    const open = candles.open[idx];
    const close = candles.close[idx];
    const high = candles.high[idx];
    const low = candles.low[idx];

    const categoryText = candleCategoryText(chart, catIdx);
    if (categoryText !== "") {
        grid.push([categoryText]);
    }

    if (splitIdx >= 0 && chart._splitPrefixes.length > 1) {
        const prefix = chart._splitPrefixes[splitIdx];
        if (prefix) {
            grid.push([prefix]);
        }
    }

    const slots = chart._slots;
    if (slots.mid >= 0) {
        for (const [label, field] of BOX_TOOLTIP_ROWS) {
            const column = chart._columnSlots[slots[field]];
            if (column) {
                const format = chart.getColumnFormatter(column, "value");
                grid.push([label, format(candles[field][idx])]);
            }
        }

        return grid;
    }

    const openFmt = chart.getColumnFormatter(
        chart._columnSlots[slots.open],
        "value",
    );
    const closeFmt = chart.getColumnFormatter(
        chart._columnSlots[slots.close],
        "value",
    );
    const highFmt = chart.getColumnFormatter(
        chart._columnSlots[slots.high],
        "value",
    );
    const lowFmt = chart.getColumnFormatter(
        chart._columnSlots[slots.low],
        "value",
    );
    grid.push(["Open", openFmt(open)]);
    grid.push(["Close", closeFmt(close)]);
    grid.push(["High", highFmt(high)]);
    grid.push(["Low", lowFmt(low)]);

    return grid;
}

export function candleCategoryText(
    chart: CandlestickChart,
    catIdx: number,
): string {
    if (
        chart._categoryAxisMode === "numeric" &&
        chart._numericCategoryDomain &&
        chart._categoryPositions
    ) {
        const v = chart._categoryPositions[catIdx];
        const xColumn = chart._groupBy[0];
        return chart.getColumnFormatter(xColumn, "value")(v);
    }

    if (chart._rowPaths.length > 0) {
        const parts: string[] = [];
        for (const rp of chart._rowPaths) {
            const s = rp.labels[catIdx] ?? "";
            if (s) {
                parts.push(s);
            }
        }

        return parts.join(" › ");
    }

    return `Row ${catIdx + chart._rowOffset}`;
}
