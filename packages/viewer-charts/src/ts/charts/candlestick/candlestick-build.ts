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

import type { DateFormatModifiers } from "@perspective-dev/viewer";
import type { ColumnDataMap } from "../../data/view-reader.ts";
import { buildSplitGroups } from "../../data/split-groups.ts";
import type { CategoricalLevel } from "../../axis/categorical-axis.ts";
import {
    resolveAxisMode,
    resolveCategoryAxis,
    resolveNumericCategoryDomain,
    type AxisMode,
    type NumericCategoryDomain,
} from "../common/category-axis-resolver.ts";
import { computeSlotGeometry } from "../common/band-layout.ts";
import { FacetRanges } from "../../layout/facet-axes.ts";

/**
 * Which `columns` slot feeds each field of a candle record, `-1` for a field the chart type has no slot for.
 */
export interface CandleSlotLayout {
    mid: number;
    open: number;
    close: number;
    high: number;
    low: number;
}

export const OHLC_SLOTS: CandleSlotLayout = {
    mid: -1,
    open: 0,
    close: 1,
    high: 2,
    low: 3,
};

export const BOX_SLOTS: CandleSlotLayout = {
    mid: 0,
    open: 1,
    close: 2,
    low: 3,
    high: 4,
};

/**
 * The slot whose column a record cannot be built without.
 */
export function anchorSlot(slots: CandleSlotLayout): number {
    return slots.mid >= 0 ? slots.mid : slots.open;
}

/**
 * Where each split's run starts in a buffer holding, in record order, the records `include` accepts, with the total as a final entry.
 */
export function splitRunOffsets(
    candles: CandleColumns,
    numSplits: number,
    include: (i: number) => boolean,
): Uint32Array {
    const offsets = new Uint32Array(numSplits + 1);
    for (let i = 0; i < candles.count; i++) {
        if (include(i)) {
            offsets[candles.splitIdx[i] + 1]++;
        }
    }

    for (let p = 0; p < numSplits; p++) {
        offsets[p + 1] += offsets[p];
    }

    return offsets;
}

/**
 * The run of `offsets` for one split, or the whole buffer when no split is given.
 */
export function splitRun(
    offsets: Uint32Array,
    split: number | undefined,
): { first: number; count: number } {
    if (split === undefined) {
        return { first: 0, count: offsets[offsets.length - 1] };
    }

    return {
        first: offsets[split],
        count: offsets[split + 1] - offsets[split],
    };
}

export interface CandleSeriesInfo {
    seriesId: number;
    splitIdx: number;
    splitKey: string;
    label: string;
}

/**
 * Logical candle record. Synthesized on demand from {@link CandleColumns}
 * via {@link readCandleRecord} for tooltip / hover paths. The pipeline
 * never materializes these — see `CandleColumns` for the columnar
 * storage that replaces the legacy `CandleRecord[]`.
 */
export interface CandleRecord {
    catIdx: number;
    splitIdx: number;
    seriesId: number;
    xCenter: number;
    halfWidth: number;
    open: number;
    close: number;
    high: number;
    low: number;
    mid: number;
    isUp: boolean;
}

/**
 * Columnar storage for the candle record set. Replaces the legacy
 * `CandleRecord[]` to avoid per-record POJO allocation at scale.
 *
 * Records are appended in `(splitIdx, catIdx)` order as the pipeline
 * loop is structured (outer split, inner category) — both `xCenter` and
 * `catIdx` are monotonically non-decreasing within a split, which the
 * hit-test uses for binary-search narrowing.
 *
 * `count` is the active record count; the underlying typed arrays may
 * be over-allocated for capacity reuse across builds.
 */
export interface CandleColumns {
    count: number;
    catIdx: Int32Array;
    splitIdx: Int32Array;
    seriesId: Int32Array;
    xCenter: Float64Array;
    halfWidth: Float64Array;
    open: Float64Array;
    close: Float64Array;
    high: Float64Array;
    low: Float64Array;

    /**
     * Written by the box row loop only.
     */
    mid: Float64Array;

    /**
     * 1 = up (close ≥ open), 0 = down.
     */
    isUp: Uint8Array;
}

export function emptyCandleColumns(): CandleColumns {
    return {
        count: 0,
        catIdx: new Int32Array(0),
        splitIdx: new Int32Array(0),
        seriesId: new Int32Array(0),
        xCenter: new Float64Array(0),
        halfWidth: new Float64Array(0),
        open: new Float64Array(0),
        close: new Float64Array(0),
        high: new Float64Array(0),
        low: new Float64Array(0),
        mid: new Float64Array(0),
        isUp: new Uint8Array(0),
    };
}

/**
 * Reuse `prev`'s typed arrays when capacity is sufficient, else allocate
 * fresh. Resets `count` to 0; pipeline writes from index 0.
 */
export function ensureCandleColumnsCapacity(
    prev: CandleColumns | null,
    capacity: number,
): CandleColumns {
    if (prev && prev.catIdx.length >= capacity) {
        prev.count = 0;
        return prev;
    }

    return {
        count: 0,
        catIdx: new Int32Array(capacity),
        splitIdx: new Int32Array(capacity),
        seriesId: new Int32Array(capacity),
        xCenter: new Float64Array(capacity),
        halfWidth: new Float64Array(capacity),
        open: new Float64Array(capacity),
        close: new Float64Array(capacity),
        high: new Float64Array(capacity),
        low: new Float64Array(capacity),
        mid: new Float64Array(capacity),
        isUp: new Uint8Array(capacity),
    };
}

/**
 * Synthesize a {@link CandleRecord} POJO for record `i`. Used by
 * tooltip / pinned tooltip / hover return paths; not called in any
 * frame-rate hot loop.
 */
export function readCandleRecord(cols: CandleColumns, i: number): CandleRecord {
    return {
        catIdx: cols.catIdx[i],
        splitIdx: cols.splitIdx[i],
        seriesId: cols.seriesId[i],
        xCenter: cols.xCenter[i],
        halfWidth: cols.halfWidth[i],
        open: cols.open[i],
        close: cols.close[i],
        high: cols.high[i],
        low: cols.low[i],
        mid: cols.mid[i],
        isUp: cols.isUp[i] !== 0,
    };
}

export interface CandlestickPipelineInput {
    columns: ColumnDataMap;
    numRows: number;
    columnSlots: (string | null)[];

    /**
     * Which entry of `columnSlots` feeds each record field.
     */
    slots: CandleSlotLayout;
    groupBy: string[];
    splitBy: string[];

    /**
     * Source-column types for `group_by` columns. Same shape as the bar
     * pipeline — used to stringify non-string row-paths and to enable
     * numeric-axis mode for a single non-string non-boolean group_by.
     */
    groupByTypes: Record<string, string>;

    /** Per-column `timeZone`/`hour12` adaptive date labels apply. */
    dateModifiers?: ReadonlyMap<string, DateFormatModifiers>;

    /**
     * Band-slot geometry knobs sourced from
     * {@link PluginConfig.band_inner_frac} / `bar_inner_pad`. Forwarded
     * to `computeSlotGeometry`. Replace the `BAND_INNER_FRAC` /
     * `BAR_INNER_PAD` constants.
     */
    bandInnerFrac: number;
    barInnerPad: number;

    /**
     * Lay every split out across the full band, for one facet cell per split.
     */
    facetSplits?: boolean;

    /**
     * Reusable scratch — pipeline writes records into the typed arrays
     * in place. Pass the previous build's columns to amortize
     * allocation across data reloads.
     */
    scratchCandles?: CandleColumns | null;
}

export type { NumericCategoryDomain };

export interface CandlestickPipelineResult {
    splitPrefixes: string[];
    rowPaths: CategoricalLevel[];
    numCategories: number;
    rowOffset: number;

    /**
     * Axis mode discriminator (see bar-build for semantics).
     */
    axisMode: AxisMode;
    numericCategoryDomain: NumericCategoryDomain | null;

    /**
     * Per-category X position (real data units) in numeric mode.
     */
    categoryPositions: Float64Array | null;
    series: CandleSeriesInfo[];
    candles: CandleColumns;

    /**
     * Record index where each split's contiguous run starts, with the record count as a final entry.
     */
    splitOffsets: Uint32Array;
    yDomain: { min: number; max: number };

    /**
     * Each split's own value range, indexed by `splitIdx` — `yDomain`
     * is their union — and its first / last category carrying a record
     * (`[2p]`, `[2p + 1]`; `-1` for a split with none). Set only for a
     * `facetSplits` build with more than one split, where a facet cell
     * can fit its axes to its own data (`facet_axis_mode`).
     */
    facetYRanges: FacetRanges | null;
    facetCatSpans: Int32Array | null;
}

interface SeriesColumns {
    midCol: ArrayLike<unknown> | null;
    openCol: ArrayLike<unknown> | null;
    closeCol: ArrayLike<unknown> | null;
    highCol: ArrayLike<unknown> | null;
    lowCol: ArrayLike<unknown> | null;
    midValid: Uint8Array | null;
    openValid: Uint8Array | null;
    closeValid: Uint8Array | null;
    highValid: Uint8Array | null;
    lowValid: Uint8Array | null;
}

const NO_SERIES_COLUMNS: SeriesColumns = {
    midCol: null,
    openCol: null,
    closeCol: null,
    highCol: null,
    lowCol: null,
    midValid: null,
    openValid: null,
    closeValid: null,
    highValid: null,
    lowValid: null,
};

function cellOr(
    col: ArrayLike<unknown> | null,
    valid: Uint8Array | null,
    row: number,
    fallback: number,
): number {
    if (!col || (valid && !((valid[row >> 3] >> (row & 7)) & 1))) {
        return fallback;
    }

    const v = col[row] as number;
    return isFinite(v) ? v : fallback;
}

function writeCandleRecords(
    candles: CandleColumns,
    seriesCols: SeriesColumns[],
    N: number,
    rowOffset: number,
    categoryPositions: Float64Array | null,
    slotWidth: number,
    halfWidth: number,
): { count: number; min: number; max: number } {
    const P = seriesCols.length;
    const halfP = (P - 1) / 2;
    let write = 0;
    let yMin = Infinity;
    let yMax = -Infinity;
    for (let p = 0; p < P; p++) {
        const sc = seriesCols[p];
        const openCol = sc.openCol;
        if (!openCol) {
            continue;
        }

        const closeCol = sc.closeCol;
        const highCol = sc.highCol;
        const lowCol = sc.lowCol;
        const openValid = sc.openValid;
        const closeValid = sc.closeValid;
        const highValid = sc.highValid;
        const lowValid = sc.lowValid;
        const slotOffset = (p - halfP) * slotWidth;

        for (let catI = 0; catI < N; catI++) {
            const row = catI + rowOffset;

            // Inlined valid-bit test (was a closure in the legacy build).
            if (openValid && !((openValid[row >> 3] >> (row & 7)) & 1)) {
                continue;
            }

            const open = openCol[row] as number;
            if (!isFinite(open)) {
                continue;
            }

            // Close fallback: explicit close column → next row's open →
            // own open (degenerate). Each branch inlines the validity
            // check to avoid a per-row closure.
            let close: number;
            if (
                closeCol &&
                (!closeValid || ((closeValid[row >> 3] >> (row & 7)) & 1) !== 0)
            ) {
                const v = closeCol[row] as number;
                close = isFinite(v) ? v : open;
            } else {
                const nextRow = catI < N - 1 ? catI + 1 + rowOffset : row;
                if (
                    !openValid ||
                    ((openValid[nextRow >> 3] >> (nextRow & 7)) & 1) !== 0
                ) {
                    const v = openCol[nextRow] as number;
                    close = isFinite(v) ? v : open;
                } else {
                    close = open;
                }
            }

            let high: number;
            if (
                highCol &&
                (!highValid || ((highValid[row >> 3] >> (row & 7)) & 1) !== 0)
            ) {
                const v = highCol[row] as number;
                high = isFinite(v) ? v : open > close ? open : close;
            } else {
                high = open > close ? open : close;
            }

            let low: number;
            if (
                lowCol &&
                (!lowValid || ((lowValid[row >> 3] >> (row & 7)) & 1) !== 0)
            ) {
                const v = lowCol[row] as number;
                low = isFinite(v) ? v : open < close ? open : close;
            } else {
                low = open < close ? open : close;
            }

            const center = categoryPositions ? categoryPositions[catI] : catI;
            const xCenter = center + slotOffset;
            const isUp = close >= open ? 1 : 0;

            candles.catIdx[write] = catI;
            candles.splitIdx[write] = p;
            candles.seriesId[write] = p;
            candles.xCenter[write] = xCenter;
            candles.halfWidth[write] = halfWidth;
            candles.open[write] = open;
            candles.close[write] = close;
            candles.high[write] = high;
            candles.low[write] = low;
            candles.isUp[write] = isUp;
            write++;

            if (low < yMin) {
                yMin = low;
            }

            if (high > yMax) {
                yMax = high;
            }
        }
    }

    return { count: write, min: yMin, max: yMax };
}

function writeBoxRecords(
    candles: CandleColumns,
    seriesCols: SeriesColumns[],
    numCategories: number,
    rowOffset: number,
    categoryPositions: Float64Array | null,
    slotWidth: number,
    halfWidth: number,
): { count: number; min: number; max: number } {
    const P = seriesCols.length;
    const halfP = (P - 1) / 2;
    let write = 0;
    let min = Infinity;
    let max = -Infinity;
    for (let p = 0; p < P; p++) {
        const sc = seriesCols[p];
        const midCol = sc.midCol;
        if (!midCol) {
            continue;
        }

        const slotOffset = (p - halfP) * slotWidth;
        for (let catI = 0; catI < numCategories; catI++) {
            const row = catI + rowOffset;
            const mid = cellOr(midCol, sc.midValid, row, NaN);
            if (!isFinite(mid)) {
                continue;
            }

            const q1 = cellOr(sc.openCol, sc.openValid, row, mid);
            const q3 = cellOr(sc.closeCol, sc.closeValid, row, mid);
            const bodyLow = q1 < q3 ? q1 : q3;
            const bodyHigh = q1 < q3 ? q3 : q1;
            const low = cellOr(sc.lowCol, sc.lowValid, row, bodyLow);
            const high = cellOr(sc.highCol, sc.highValid, row, bodyHigh);
            const center = categoryPositions ? categoryPositions[catI] : catI;

            candles.catIdx[write] = catI;
            candles.splitIdx[write] = p;
            candles.seriesId[write] = p;
            candles.xCenter[write] = center + slotOffset;
            candles.halfWidth[write] = halfWidth;
            candles.open[write] = q1;
            candles.close[write] = q3;
            candles.high[write] = high;
            candles.low[write] = low;
            candles.mid[write] = mid;
            candles.isUp[write] = q3 >= q1 ? 1 : 0;
            write++;

            min = Math.min(min, low, bodyLow, mid);
            max = Math.max(max, high, bodyHigh, mid);
        }
    }

    return { count: write, min, max };
}

const EMPTY_RESULT: Omit<CandlestickPipelineResult, "candles"> = {
    splitPrefixes: [],
    rowPaths: [],
    numCategories: 0,
    rowOffset: 0,
    axisMode: { mode: "category" },
    numericCategoryDomain: null,
    categoryPositions: null,
    series: [],
    splitOffsets: new Uint32Array(1),
    yDomain: { min: 0, max: 1 },
    facetYRanges: null,
    facetCatSpans: null,
};

/**
 * Pure pipeline: turn a raw `ColumnDataMap` into a columnar
 * {@link CandleColumns}. Column slots (Open / Close / High / Low) mirror
 * d3fc's convention:
 *   - `Open` is required.
 *   - `Close` falls back to the next row's Open (last row: own Open).
 *   - `High` falls back to `max(open, close)`.
 *   - `Low` falls back to `min(open, close)`.
 *
 * The fallbacks apply per series when `split_by` is active, so each
 * split reads the "next row" from its own series.
 */
export function buildCandlestickPipeline(
    input: CandlestickPipelineInput,
): CandlestickPipelineResult {
    const {
        columns,
        numRows,
        columnSlots,
        slots,
        groupBy,
        splitBy,
        groupByTypes,
        dateModifiers,
        bandInnerFrac,
        barInnerPad,
        facetSplits,
        scratchCandles,
    } = input;
    const axisMode = resolveAxisMode(groupBy, groupByTypes);

    const baseOf = (slot: number) => (slot >= 0 && columnSlots[slot]) || "";
    const isBox = slots.mid >= 0;
    const anchorBase = baseOf(anchorSlot(slots));
    if (!anchorBase) {
        return { ...EMPTY_RESULT, candles: emptyCandleColumns() };
    }

    const midBase = baseOf(slots.mid);
    const openBase = baseOf(slots.open);
    const closeBase = baseOf(slots.close);
    const highBase = baseOf(slots.high);
    const lowBase = baseOf(slots.low);

    // Split-prefix resolution. Each split provides its own Open column
    // (required) and may provide any subset of Close / High / Low.
    const splitPrefixes: string[] = [];
    if (splitBy.length > 0) {
        const aggregates = [
            midBase,
            openBase,
            closeBase,
            highBase,
            lowBase,
        ].filter((base) => base !== "");

        for (const g of buildSplitGroups(columns, [anchorBase], aggregates)) {
            if (g.colNames.has(anchorBase)) {
                splitPrefixes.push(g.prefix);
            }
        }

        if (splitPrefixes.length === 0) {
            splitPrefixes.push("");
        }
    } else {
        splitPrefixes.push("");
    }

    const levelTypes = groupBy.map((name) => groupByTypes[name] ?? "string");
    const { rowPaths, numCategories, rowOffset } = resolveCategoryAxis(
        columns,
        numRows,
        groupBy.length,
        levelTypes,
        axisMode,
        groupBy.map((name) => dateModifiers?.get(name)),
    );
    if (numCategories === 0) {
        return {
            ...EMPTY_RESULT,
            axisMode,
            splitPrefixes,
            rowPaths,
            rowOffset,
            candles: emptyCandleColumns(),
        };
    }

    const P = splitPrefixes.length;
    const series: CandleSeriesInfo[] = [];
    for (let p = 0; p < P; p++) {
        const splitKey = splitPrefixes[p];
        series.push({
            seriesId: p,
            splitIdx: p,
            splitKey,
            label: splitKey === "" ? anchorBase : splitKey,
        });
    }

    // Numeric-mode category positions — read from `__ROW_PATH_0__` so
    // candles anchor at real data values (e.g. ms-since-epoch) instead
    // of logical category indices.
    let categoryPositions: Float64Array | null = null;
    let numericCategoryDomain: NumericCategoryDomain | null = null;
    let numericBandWidth = 1;
    if (axisMode.mode === "numeric" && numCategories > 0) {
        const rp = columns.get("__ROW_PATH_0__");
        const resolved = resolveNumericCategoryDomain(
            rp?.values,
            numCategories,
            rowOffset,
            groupBy[0] ?? "",
            axisMode.numericType === "date" ||
                axisMode.numericType === "datetime",
            axisMode.numericType === "datetime"
                ? dateModifiers?.get(groupBy[0])
                : undefined,
        );
        if (resolved) {
            categoryPositions = resolved.categoryPositions;
            numericCategoryDomain = resolved.numericCategoryDomain;
            numericBandWidth = resolved.numericCategoryDomain.bandWidth;
        }
    }

    const baseSlot = computeSlotGeometry(
        facetSplits ? 1 : P,
        bandInnerFrac,
        barInnerPad,
    );
    const slotWidth = baseSlot.slotWidth * numericBandWidth;
    const halfWidth = baseSlot.halfWidth * numericBandWidth;

    // Per-series column references (resolved once, not per row).
    const seriesCols: SeriesColumns[] = [];
    for (let p = 0; p < P; p++) {
        const prefix = splitPrefixes[p];
        const nm = (base: string) =>
            prefix === "" ? base : `${prefix}|${base}`;
        const col = (base: string) => (base ? columns.get(nm(base)) : null);
        const midCol = col(midBase);
        const openCol = col(openBase);
        if (!(isBox ? midCol : openCol)?.values) {
            seriesCols.push(NO_SERIES_COLUMNS);
            continue;
        }

        const closeCol = col(closeBase);
        const highCol = col(highBase);
        const lowCol = col(lowBase);
        seriesCols.push({
            midCol: midCol?.values ?? null,
            openCol: openCol?.values ?? null,
            closeCol: closeCol?.values ?? null,
            highCol: highCol?.values ?? null,
            lowCol: lowCol?.values ?? null,
            midValid: midCol?.valid ?? null,
            openValid: openCol?.valid ?? null,
            closeValid: closeCol?.valid ?? null,
            highValid: highCol?.valid ?? null,
            lowValid: lowCol?.valid ?? null,
        });
    }

    // Pre-allocate columnar candle storage at N*P upper bound. The
    // pipeline emits at most one record per (split, cat) cell.
    const cap = numCategories * P;
    const candles = ensureCandleColumnsCapacity(scratchCandles ?? null, cap);
    const write = isBox ? writeBoxRecords : writeCandleRecords;
    const out = write(
        candles,
        seriesCols,
        numCategories,
        rowOffset,
        categoryPositions,
        facetSplits ? 0 : slotWidth,
        halfWidth,
    );
    candles.count = out.count;
    const splitOffsets = splitRunOffsets(candles, P, () => true);

    // Facet-grid builds also keep each split's own value range and
    // category span, from the same fields the writers fold into the
    // shared extent (`low` / `high`, plus the body and median on a box).
    let facetYRanges: FacetRanges | null = null;
    let facetCatSpans: Int32Array | null = null;
    if (facetSplits && P > 1) {
        facetYRanges = new FacetRanges();
        facetYRanges.reset(P);
        facetCatSpans = new Int32Array(2 * P).fill(-1);
        for (let i = 0; i < candles.count; i++) {
            const p = candles.splitIdx[i];
            let lo = candles.low[i];
            let hi = candles.high[i];
            if (isBox) {
                const q1 = candles.open[i];
                const q3 = candles.close[i];
                const mid = candles.mid[i];
                lo = Math.min(lo, q1, q3, mid);
                hi = Math.max(hi, q1, q3, mid);
            }

            facetYRanges.widen(p, lo, hi);

            const cat = candles.catIdx[i];
            const at = 2 * p;
            if (facetCatSpans[at] < 0 || cat < facetCatSpans[at]) {
                facetCatSpans[at] = cat;
            }

            if (cat > facetCatSpans[at + 1]) {
                facetCatSpans[at + 1] = cat;
            }
        }
    }

    let yMin = out.min;
    let yMax = out.max;

    if (!isFinite(yMin) || !isFinite(yMax)) {
        yMin = 0;
        yMax = 1;
    } else if (yMin === yMax) {
        // Zero-height domain: pad symmetrically so the axis renders.
        const pad = Math.max(Math.abs(yMin), 1) * 0.05;
        yMin -= pad;
        yMax += pad;
    }

    return {
        splitPrefixes,
        rowPaths,
        numCategories,
        rowOffset,
        axisMode,
        numericCategoryDomain,
        categoryPositions,
        series,
        candles,
        splitOffsets,
        yDomain: { min: yMin, max: yMax },
        facetYRanges,
        facetCatSpans,
    };
}
