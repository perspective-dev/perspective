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

import type { ColumnDataMap } from "../../data/view-reader.ts";
import type { WebGLContextManager } from "../../webgl/context-manager.ts";
import { chartHitFromTarget, type ClickTarget } from "../../event-detail.ts";
import type { ZoomConfig } from "../../interaction/zoom-controller.ts";
import type { FacetGrid } from "../../layout/facet-grid.ts";
import { CategoricalYChart } from "../common/categorical-y-chart.ts";
import { type PlotRect } from "../../layout/plot-layout.ts";
import { type AxisDomain } from "../../axis/numeric-axis.ts";
import type {
    CategoricalDomain,
    CategoricalLevel,
} from "../../axis/categorical-axis.ts";
import {
    buildGroupRuns,
    maxDictLength,
} from "../../axis/categorical-axis-core.ts";
import type { RidgeStack } from "../../layout/ridge-stack.ts";
import { isLastGroupByMode, isRidgeMode, type PluginConfig } from "../chart.ts";
import {
    BAR_TYPE_BAR,
    buildSeriesPipeline,
    readBarRecord,
    type SeriesChartRecord,
    type NumericCategoryDomain,
    type SeriesInfo,
    type SeriesPipelineResult,
    type BarColumns,
    emptyBarColumns,
} from "./series-build.ts";
import {
    renderBarFrame,
    renderBarChromeOverlay,
    uploadBarInstances,
    invalidateGlyphBuffers,
    rebuildGlyphBuffers,
} from "./series-render.ts";
import {
    type PinnedRecordKey,
    findPinnedRecord,
    handleBarHover,
    handleBarLegendClick,
    showBarPinnedTooltip,
    showBarPinnedTooltipForSample,
} from "./series-interact.ts";
import { resolvePalette } from "../../theme/palette.ts";
import {
    resolveRidgeColor,
    resolveSeriesColorOverride,
} from "./series-type.ts";
import { LineGlyph } from "./glyphs/draw-lines.ts";
import { ScatterGlyph } from "./glyphs/draw-scatter.ts";
import { AreaGlyph } from "./glyphs/draw-areas.ts";
import { createQuadCornerBuffer } from "../../webgl/instanced-attrs.ts";
import { compileProgram } from "../../webgl/program-cache.ts";
import {
    expandDomainInPlace,
    expandFacetRangesInPlace,
    type Domain,
} from "../common/expand-domain.ts";
import type { FacetRanges } from "../../layout/facet-axes.ts";
import {
    createLastGroupBySplitScratch,
    lastGroupBySplit,
    type LastGroupBySplit,
    type LastGroupBySplitScratch,
} from "../../data/last-group-by-split.ts";
import barVert from "../../shaders/bar.vert.glsl";
import barFrag from "../../shaders/bar.frag.glsl";

/**
 * Per-frame memo of the auto-fit value extent for a {@link SeriesChart},
 * keyed on the visible categorical window. Two axis slots (`left*` /
 * `right*`) because dual-axis bar charts refit independently.
 */
export interface SeriesAutoFitCache {
    catMin: number;
    catMax: number;
    hidden: Set<number>;
    leftMin: number;
    leftMax: number;
    hasLeft: boolean;
    rightMin: number;
    rightMax: number;
    hasRight: boolean;
}

/**
 * One paint pass: the contiguous span of aggregates (`columns` indices,
 * inclusive) sharing a glyph type. See {@link SeriesChart._glyphRuns}.
 */
export interface GlyphRun {
    chartType: SeriesInfo["chartType"];
    aggStart: number;
    aggEnd: number;
}

export interface CachedLocations {
    u_proj_left: WebGLUniformLocation | null;
    u_proj_right: WebGLUniformLocation | null;
    u_hover_series: WebGLUniformLocation | null;
    u_horizontal: WebGLUniformLocation | null;
    a_corner: number;
    a_x_center: number;
    a_half_width: number;
    a_y0: number;
    a_y1: number;
    a_color: number;
    a_series_id: number;
    a_axis: number;
}

/**
 * Bar chart. Fields are package-internal (no `private`) so helper modules
 * in this folder can read/write them.
 *
 * Orientation: vertical (Y Bar) is the default — categorical X, numeric
 * Y. When `_isHorizontal` is true (X Bar) the roles swap: numeric X,
 * categorical Y reading top-to-bottom. The data pipeline + instance
 * attributes stay in *logical* coordinates (xCenter = category center,
 * y0/y1 = value extent); the swap happens in three places only:
 *   1. Projection matrix (`bar-render.ts`) — args reordered, Y flipped.
 *   2. Vertex shader — `u_horizontal` uniform transposes position.
 *   3. Chrome (`bar-axis.ts`) — categorical axis moves from bottom to
 *      left; numeric axis from left to bottom.
 * Hit-testing reads the swapped pixel→data mapping via the projected
 * `PlotLayout`, so its logical comparisons don't need changes.
 */
export class SeriesChart extends CategoricalYChart {
    readonly _isHorizontal: boolean;

    /**
     * Whether the CURRENT build lays faceted splits out as overlapping ridges (a ridge `facet_mode` on a vertical chart), stamped at build time like `_facetActive`.
     */
    _ridgeline = false;

    constructor(orientation: "vertical" | "horizontal" = "vertical") {
        super();
        this._isHorizontal = orientation === "horizontal";
    }

    /**
     * Lock the categorical axis — scrolling through category indices
     * isn't meaningful, and the layout code assumes all categories are
     * always present. The value axis stays freely zoomable.
     */
    protected override getZoomConfig(): ZoomConfig {
        return { lockAxis: this._isHorizontal ? "x" : "y" };
    }

    /**
     * Chrome-only repaint for legend scroll / floating-legend drag —
     * the same lightweight path hover updates use. No GL pass; the
     * composite re-presents over the retained plot bitmap.
     */
    repaintChrome(): void {
        renderBarChromeOverlay(this);
    }

    _locations: CachedLocations | null = null;

    // Series-specific categorical-axis bookkeeping. `_rowPaths`,
    // `_numCategories`, `_rowOffset`, `_program`, `_cornerBuffer`,
    // `_lastLayout`, `_lastXDomain`, `_lastYDomain`, `_lastYTicks`, and
    // `_autoFitValue` all live on `CategoricalYChart`.
    _aggregates: string[] = [];
    _splitPrefixes: string[] = [];
    _series: SeriesInfo[] = [];

    _effectiveGroupBy: string[] = [];

    _lastGroupBySplit: LastGroupBySplit | null = null;

    _lastGroupByScratch: LastGroupBySplitScratch =
        createLastGroupBySplitScratch();

    /**
     * Whether the CURRENT build's geometry was produced for facet-grid
     * mode (`facet_mode: "grid"` with real splits). The render / hover
     * paths branch on this — never on the live `_facetConfig` — so a
     * `setPluginConfig` that flips `facet_mode` between a build and a
     * redraw can't pair grid-mode rendering with overlay-built stack
     * geometry (or vice versa). The host always follows a
     * `plugin.restore` with an `update` → `loadAndRender`, so the flag
     * catches up one build later.
     */
    _facetActive = false;

    /**
     * Facet grid of the most recent faceted frame — one cell per
     * split group. `null` in overlay / no-split frames. Read by the
     * chrome overlay, hover hit-test, and tooltip pin to resolve the
     * per-facet `PlotLayout`.
     */
    _facetGrid: FacetGrid | null = null;

    /**
     * Per-split contiguous instance ranges in the uploaded bar
     * buffers, indexed by `splitIdx`. Populated by
     * `uploadBarInstances` when `_facetActive` (instances are emitted
     * split-major); `null` in overlay mode. Each facet's draw binds
     * the instance attributes at `start` and draws `count` instances.
     */
    _facetBarRanges: { start: number; count: number }[] | null = null;

    /**
     * Paint order of the current build: consecutive aggregates sharing
     * a glyph type, merged into runs, in `columns` declaration order
     * (`aggIdx` ascending — later columns paint on top). The frame
     * draws one pass per run; a homogeneous chart is a single run and
     * degenerates to the legacy one-pass-per-type path. `aggEnd` is
     * inclusive.
     */
    _glyphRuns: GlyphRun[] = [];

    /**
     * Per-aggregate contiguous instance ranges in the uploaded bar
     * buffers, indexed by `aggIdx` — the overlay-mode counterpart of
     * `_facetBarRanges`, populated by `uploadBarInstances`' aggregate
     * counting sort. `null` until first upload.
     */
    _barAggRanges: { start: number; count: number }[] | null = null;

    /**
     * Faceted per-(split, aggregate) instance ranges,
     * `[splitIdx][aggIdx]` — instances are emitted split-major then
     * aggregate-ordered, so a facet's glyph-run slice is contiguous.
     * `null` in overlay mode.
     */
    _facetBarAggRanges: { start: number; count: number }[][] | null = null;

    /**
     * Columnar bar/area record storage. Indexed by bar slot in
     * `[0, _bars.count)`. Replaces the legacy `SeriesChartRecord[]` to
     * avoid per-record POJO allocation on data load.
     */
    _bars: BarColumns = emptyBarColumns();

    /**
     * Pre-partitioned series indices by glyph type — populated at the end
     * of `uploadAndRender` and reused across frames. Eliminates per-glyph
     * `chart._series.filter(...)` allocations in the render loop. Each
     * holds the full list of that type (including hidden series); the
     * draw paths still skip hidden via `_hiddenSeries` lookup.
     */
    _barSeries: SeriesInfo[] = [];
    _lineSeries: SeriesInfo[] = [];
    _scatterSeries: SeriesInfo[] = [];
    _areaSeries: SeriesInfo[] = [];

    /**
     * Cached primary / secondary axis labels — `_series.filter().map().
     * dedupe().join()` per axis, recomputed only on series-set change.
     */
    _primaryValueLabel = "";
    _altValueLabel = "";

    /**
     * Per-side value-axis mode. `"category"` fires when every
     * aggregate on that side is post-aggregation `string`-typed
     * (all-or-nothing rule, evaluated independently for primary and
     * alt). When set, `_bars[].y0`/`y1` carry dictionary slot indices
     * instead of numeric values, and the chrome overlay paints a
     * categorical axis on that side.
     *
     * Read by `series-render.ts` to construct the `BarCategoryAxis`
     * descriptor for the value-axis sides.
     */
    _leftValueAxisMode: "numeric" | "category" = "numeric";
    _rightValueAxisMode: "numeric" | "category" | null = null;
    _leftValueCategoryDomain: CategoricalDomain | null = null;
    _rightValueCategoryDomain: CategoricalDomain | null = null;

    /** The `_bars` slot of each bar or area record at `catIdx * S + seriesId`, or `-1`, for the current build. */
    _slotOf: Int32Array = new Int32Array(0);

    /** The furthest any bar record reaches from its category center, in category-axis units. */
    _slotReach = 0;

    /** The ridge labels of the current ridge-mode build, one row per split. */
    _ridgeDomain: CategoricalDomain | null = null;

    /** The largest value of each ridge in the current ridge-mode build. */
    _ridgeMax: Float64Array | null = null;

    /** The baseline row coordinate of each ridge, `0..P-1`. */
    _ridgeTicks: number[] = [];

    /** The ridge layout of the most recent ridge-mode frame. */
    _ridgeStack: RidgeStack | null = null;

    /** Opaque ridge fill colors at `seriesId * 3`, keyed by the palette, theme and opacity they were mixed from. */
    _ridgeFill: {
        colors: Float32Array;
        palette: unknown;
        theme: unknown;
        opacity: number;
    } | null = null;

    /**
     * Cached Y-color buffer state for `uploadBarColors` short-circuit.
     * `_lastUploadedColors` mirrors the bytes last shipped to the GPU;
     * `uploadBarColors` skips when the new buffer matches byte-for-byte.
     * Reset (set to `null`) on data load or palette change.
     */
    _lastUploadedColors: Float32Array | null = null;

    /**
     * Cached palette + identity-keys for short-circuiting per-frame
     * resolution. Inputs (`seriesPalette` ref, `gradientStops` ref,
     * `series.length`, `_columnsConfig` ref — per-series color
     * overrides) only change on data load, `restyle()`, or
     * `setColumnsConfig`.
     */
    _paletteCache: [number, number, number][] | null = null;
    _paletteCacheKey: {
        seriesPalette: [number, number, number][] | null;
        gradientStops: unknown;
        seriesLength: number;
        columnsConfig: unknown;
    } | null = null;

    /**
     * Reusable scratch for the build pipeline — keeps the stack ladder
     * `Float64Array(N*M)` capacity hot across data reloads. The pipeline
     * resizes if the new build's footprint exceeds capacity.
     */
    _posStackScratch: Float64Array | null = null;
    _negStackScratch: Float64Array | null = null;
    _leftDomain: { min: number; max: number } = { min: 0, max: 1 };
    _rightDomain: { min: number; max: number } | null = null;
    _hasRightAxis = false;

    /**
     * Per-split extents of the current facet-grid build, indexed by
     * `splitIdx`: each facet's own VALUE range per axis side, and its
     * first / last category carrying data (`[2p]`, `[2p + 1]`; `-1`
     * for a split with no data). The faceted frame fits a cell to
     * these when `facet_axis_mode` frees that side. `null` outside a
     * facet-grid build; the value ranges are also `null` on a
     * categorical value axis.
     */
    _facetLeftRanges: FacetRanges | null = null;
    _facetRightRanges: FacetRanges | null = null;
    _facetCatSpans: Int32Array | null = null;

    /**
     * `domain_mode: "expand"` accumulators. Hold the running union of
     * every prior build's VALUE-axis extents (primary + alt) for as
     * long as the option is active. The category axis deliberately has
     * NO accumulator: `domain_mode` scopes to the value axis only on
     * band charts (Y for the Y-family, X for X Bar) — a numeric or
     * datetime `group_by` axis always fits the current data, so a
     * streaming chart's time axis releases departed categories.
     * Cleared in `resetExpandedDomain` — wired from the worker's
     * `resetAllZooms` and from view-config mutations on the base
     * class. `null` whenever the option is `"fit"` or the accumulator
     * has just been cleared; the next build re-seeds.
     */
    _expandedLeftDomain: { min: number; max: number } | null = null;
    _expandedRightDomain: { min: number; max: number } | null = null;

    /**
     * The same accumulators per facet, keyed by split label so a
     * facet keeps its history when splits are added or reordered.
     * Same lifetime and reset triggers as the pair above.
     */
    _expandedFacetLeft: Map<string, Domain> | null = null;
    _expandedFacetRight: Map<string, Domain> | null = null;

    /**
     * The axis partition (per-aggregate axis side) the expand
     * accumulators were accumulated under. An accumulator is only
     * meaningful for the partition that produced it: when an aggregate
     * moves sides (`columns_config.alt_axis` pin via a config-only
     * `update()`, or a data-driven `auto_alt_y_axis` flip), the side it
     * LEFT would otherwise retain its extent forever — the departed
     * column's range never leaves the primary axis. A signature
     * mismatch resets BOTH accumulators before the union. Keyed per
     * AGGREGATE (not per series) so split-group growth on a streaming
     * update never spuriously resets.
     */
    _expandedAxisSig: string | null = null;

    /**
     * Numeric category-axis state. Populated only when `group_by` has
     * exactly one level and that level is `date | datetime | integer |
     * float` (boolean → category). When set, `_bars[].xCenter` lives in
     * real data units (not logical category indices), and the
     * categorical-side axis renders as a numeric axis instead of the
     * stringified-category one.
     */
    _categoryAxisMode: "category" | "numeric" = "category";
    _numericCategoryDomain: NumericCategoryDomain | null = null;

    /**
     * Origin used to rebase category positions before f32 narrowing.
     * Datetime numeric category axes carry ~1.7e12-magnitude values
     * which f32 cannot represent below ~256ms; the GPU buffers store
     * `(xCenter - _categoryOrigin)` and the projection matrix is built
     * with the same origin so its `tx` term stays small. Leftover
     * absolute coords are still available via `_numericCategoryDomain`
     * for axis-tick formatting and `dataToPixel`. `0` in category mode
     * (where positions are small integer indices) and in non-datetime
     * numeric modes (integer / float categories also fit in f32).
     */
    _categoryOrigin = 0;

    /**
     * Cached numeric category-axis ticks for the last frame.
     */
    _lastCatTicks: number[] | null = null;

    /**
     * Per-category X coordinate in real data units (numeric axis mode),
     * or the `group_pad`-widened coordinate in category mode.
     * `null` otherwise — glyphs fall back to using `catIdx` directly as
     * the X coordinate.
     */
    _categoryPositions: Float64Array | null = null;

    _hiddenSeries: Set<number> = new Set();
    _hoveredBarIdx = -1;
    _pinnedBarIdx = -1;

    /** The identity of the pinned record, resolved again after each build. */
    _pinnedKey: PinnedRecordKey | null = null;

    /**
     * Synthetic bar record for hover hits on line / scatter glyphs that
     * don't have a real `BarRecord` in `_bars`. At most one of
     * `_hoveredBarIdx` and `_hoveredSample` is populated per frame; see
     * {@link ./bar-interact.getHoveredBar}.
     */
    _hoveredSample: SeriesChartRecord | null = null;

    // Unstacked sample grid produced by buildBarPipeline: samples[catI * S + seriesId].
    _samples: Float32Array = new Float32Array(0);
    _sampleValid: Uint8Array = new Uint8Array(0);

    /**
     * Typed glyph composition. Each glyph (line / scatter / area) owns
     * its program cache and persistent vertex buffers privately; the
     * chart routes draw / rebuild / invalidate via `_glyphs`. Bar
     * glyph state lives on the chart directly (shared bar program +
     * `_locations` + buffer pool), so it's a free function rather than
     * a class.
     */
    readonly _glyphs = {
        lines: new LineGlyph(),
        scatter: new ScatterGlyph(),
        areas: new AreaGlyph(),
    } as const;

    // Dual-axis bar charts keep a secondary Y-axis domain + ticks for
    // the right-side axis chrome.
    _lastAltYDomain: AxisDomain | null = null;
    _lastAltYTicks: number[] | null = null;

    _uploadedBars = 0;

    /**
     * Bar-record indices uploaded to the instance buffers, in dispatch
     * order. `_uploadedBars` is the active prefix length; the trailing
     * capacity is reused across data reloads / legend toggles.
     */
    _visibleBarIndices: Int32Array = new Int32Array(0);

    /**
     * Hit-test rects for legend entries. Overlay mode: one entry per
     * series (`seriesIds.length === 1`). Facet-grid mode: one entry
     * per AGGREGATE, carrying every split's seriesId — a legend
     * toggle hides/shows the aggregate across all facets at once.
     */
    _legendRects: { seriesIds: number[]; rect: PlotRect }[] = [];

    /**
     * Cached legend layout — recomputed only on series-set / palette /
     * hidden-set / theme change. Frame-rate redraws read from this
     * directly; otherwise `ctx.measureText` would run per series each
     * frame. `null` flags an invalidation; `_legendRects` is rebuilt
     * lazily on the next chrome pass.
     */
    _legendCacheValid = false;

    /**
     * Per-frame memo of the auto-fit value extent keyed on the visible
     * categorical window. Two comparisons per hit → no walk. Reset to
     * null on any mutation that would change the outcome (data reload,
     * legend toggle).
     *
     * Two axis slots because dual-axis bar charts refit left and right
     * independently.
     *
     * TODO(perf): when the visible window shrinks from a large N, the
     * linear walk over `_bars` dominates for N > ~100K. `_bars` is
     * already ordered by `catIdx`, so a binary-search pair to find the
     * visible slice drops this to O(log N + K_visible). Deferred until
     * profiling shows the walk in the hot path — current scale caps
     * keep it below 1% of frame time.
     */
    _autoFitCache: SeriesAutoFitCache | null = null;

    /**
     * The same memo per facet (indexed by `splitIdx`), for frames that
     * auto-fit each facet cell on its own. Emptied wherever
     * `_autoFitCache` is nulled.
     */
    _facetAutoFitCaches: (SeriesAutoFitCache | undefined)[] = [];

    /**
     * Per-category extent buckets. Built once per data load (and
     * rebuilt when `_hiddenSeries` changes), then read per-frame by
     * `computeVisibleValueExtent` to compute the auto-fit window over
     * the visible cat range in O(visibleCats) instead of
     * O(`bars.count`). Capacity reused across builds via
     * length-checked grow.
     *
     * Memory: 4 × Float64 + 2 × Uint8 = 34 bytes per category. For
     * typical N (≤ 1000 cats) this is < 35 KB; for high-cardinality
     * N = 100k it's 3.4 MB. Acceptable trade for eliminating the
     * O(N×M×P) per-frame walk during pan/zoom animations.
     *
     * `stride` is the number of slots per category: 1 normally, the
     * split count when the frame fits facet cells on their own — then
     * slot `catIdx * stride + splitIdx` holds one split's extent and
     * the memory above scales by the split count.
     */
    _catExtents: {
        leftMin: Float64Array;
        leftMax: Float64Array;
        rightMin: Float64Array;
        rightMax: Float64Array;
        hasLeft: Uint8Array;
        hasRight: Uint8Array;
        n: number;
        stride: number;
    } | null = null;

    /**
     * Identity of the `_hiddenSeries` set baked into `_catExtents`.
     * Pointer-compares to detect legend-toggle invalidations.
     */
    _catExtentsHidden: Set<number> | null = null;

    protected override tooltipCallbacks() {
        return {
            onHover: (mx: number, my: number) => handleBarHover(this, mx, my),
            onLeave: () => {
                if (this._hoveredBarIdx !== -1 || this._hoveredSample) {
                    this._hoveredBarIdx = -1;
                    this._hoveredSample = null;
                    if (this._glManager) {
                        // Route through the scheduler (not a direct
                        // `renderBarFrame`) so the frame is serialized
                        // against sibling charts sharing a pooled GL
                        // context in blit mode — a direct render would
                        // paint into the shared canvas outside the
                        // present cycle and leak into another plugin's
                        // frame.
                        this.requestRender(this._glManager);
                    }
                }
            },
            onClickPre: (mx: number, my: number) =>
                handleBarLegendClick(this, mx, my),
            onPin: (mx: number, my: number) => {
                // Refresh the hit-test at the click coords directly:
                // `dispatchHover` is RAF-throttled in the worker, so a
                // click that follows a mousemove in the same task may
                // arrive at `onPin` before the prior hover RAF has
                // updated `_hoveredBarIdx`. Re-running the hit-test
                // here makes the pin path independent of hover timing.
                handleBarHover(this, mx, my);
                if (this._hoveredBarIdx >= 0) {
                    const barIdx = this._hoveredBarIdx;
                    showBarPinnedTooltip(this, barIdx);
                    const rec = readBarRecord(
                        this._bars,
                        barIdx,
                        this._splitPrefixes.length,
                        this._samples,
                        this._series.length,
                    );
                    void this._emitSeriesClickSelect(rec);
                } else if (this._hoveredSample) {
                    const rec = this._hoveredSample;
                    showBarPinnedTooltipForSample(this, rec);
                    void this._emitSeriesClickSelect(rec);
                }
            },
            onUnpin: () => {
                this.emitUnselect();
            },
        };
    }

    protected override repin(): boolean {
        if (!this._pinnedKey) {
            return false;
        }

        const found = findPinnedRecord(this, this._pinnedKey);
        if (!found) {
            return false;
        }

        const target = this._seriesClickTarget(found.rec);
        const hit = target ? chartHitFromTarget(target) : undefined;
        if (found.barIdx >= 0) {
            showBarPinnedTooltip(this, found.barIdx, hit);
        } else {
            showBarPinnedTooltipForSample(this, found.rec, hit);
        }

        return true;
    }

    /**
     * Resolve a clicked bar / point into a `PerspectiveClickDetail`
     * (via `buildClickDetail`) and emit both
     * `perspective-click` and `perspective-global-filter` to the host.
     *
     * `rowIdx` derivation: the series pipeline emits one record per
     * (catIdx, agg, split) tuple, and a pivoted view has one view row
     * per category — so `catIdx + _rowOffset` is the source-view row.
     * `_aggregates[aggIdx]` is the *base* column name (no split
     * prefix). Group-by values come from per-level `_rowPaths`, split-by
     * values are recovered by splitting `_splitPrefixes[splitIdx]` on
     * the `|` delimiter the engine uses for pivoted column names.
     */
    private async _emitSeriesClickSelect(b: SeriesChartRecord): Promise<void> {
        const target = this._seriesClickTarget(b);
        if (target) {
            await this.emitClickAndSelect(target);
        }
    }

    override clickTargetAt(mx: number, my: number): ClickTarget | null {
        handleBarHover(this, mx, my);
        if (this._hoveredBarIdx >= 0) {
            const rec = readBarRecord(
                this._bars,
                this._hoveredBarIdx,
                this._splitPrefixes.length,
                this._samples,
                this._series.length,
            );

            return this._seriesClickTarget(rec);
        }

        return this._hoveredSample
            ? this._seriesClickTarget(this._hoveredSample)
            : null;
    }

    private _seriesClickTarget(b: SeriesChartRecord): ClickTarget | null {
        if (!this._aggregates[b.aggIdx]) {
            return null;
        }

        const groupByValues: (string | number | null)[] =
            this._categoryAxisMode === "numeric" && this._categoryPositions
                ? [this._categoryPositions[b.catIdx] ?? null]
                : this._rowPaths.map((level) => level.labels[b.catIdx] ?? null);
        const splitKey = this._splitPrefixes[b.splitIdx] ?? "";
        const last = this._lastGroupBySplit;
        if (last) {
            const entry = last.prefixes.get(splitKey);
            const V = last.values.length;
            const row = entry
                ? last.sourceRow[(b.catIdx + this._rowOffset) * V + entry.value]
                : -1;

            groupByValues.push(entry ? last.values[entry.value] : null);
            return {
                rowIdx: row >= 0 ? row : null,
                columnName: this._aggregates[b.aggIdx],
                groupByValues,
                splitByValues:
                    entry && entry.facet !== "" ? entry.facet.split("|") : [],
            };
        }

        const splitByValues =
            this._splitBy.length > 0 && splitKey !== ""
                ? splitKey.split("|")
                : [];

        return {
            rowIdx: b.catIdx + this._rowOffset,
            columnName: this._aggregates[b.aggIdx],
            groupByValues,
            splitByValues,
        };
    }

    async uploadAndRender(
        glManager: WebGLContextManager,
        columns: ColumnDataMap,
        startRow: number,
        endRow: number,
    ): Promise<void> {
        this._glManager = glManager;
        const gl = glManager.gl;

        if (startRow !== 0) {
            // Bar charts render a single consolidated pass — the viewer
            // should not chunk this, but guard defensively.
            return;
        }

        if (!this._program) {
            const compiled = compileProgram<
                { program: WebGLProgram } & CachedLocations
            >(
                glManager,
                "bar",
                barVert,
                barFrag,
                [
                    "u_proj_left",
                    "u_proj_right",
                    "u_hover_series",
                    "u_horizontal",
                ],
                [
                    "a_corner",
                    "a_x_center",
                    "a_half_width",
                    "a_y0",
                    "a_y1",
                    "a_color",
                    "a_series_id",
                    "a_axis",
                ],
            );
            this._program = compiled.program;
            this._locations = compiled;
            this._cornerBuffer = createQuadCornerBuffer(gl);
        }

        const levelTypes = this._groupBy.map(
            (name) => this._groupByTypes[name] ?? "string",
        );
        const lastSplit = isLastGroupByMode(this._pluginConfig.facet_mode)
            ? lastGroupBySplit(
                  columns,
                  endRow,
                  this._groupBy,
                  levelTypes,
                  this._columnDateModifiers.get(
                      this._groupBy[this._groupBy.length - 1],
                  ),
                  this._lastGroupByScratch,
              )
            : null;

        this._lastGroupBySplit = lastSplit;
        this._effectiveGroupBy = lastSplit?.groupBy ?? this._groupBy;
        const splitBy = lastSplit
            ? [...this._splitBy, this._groupBy[this._groupBy.length - 1]]
            : this._splitBy;

        const facetSplits =
            splitBy.length > 0 && this._facetConfig.facet_mode === "grid";

        const result = buildSeriesPipeline({
            columns: lastSplit?.columns ?? columns,
            numRows: lastSplit?.numRows ?? endRow,
            columnSlots: this._columnSlots,
            groupBy: this._effectiveGroupBy,
            splitBy,
            groupByTypes: this._groupByTypes,
            dateModifiers: this._columnDateModifiers,
            columnsConfig: this._columnsConfig,
            defaultChartType: this._defaultChartType as
                "bar" | "line" | "scatter" | "area" | undefined,
            autoAltYAxis: this._pluginConfig.auto_alt_y_axis,
            bandInnerFrac: this._pluginConfig.band_inner_frac,
            barInnerPad: this._pluginConfig.bar_inner_pad,
            groupPad: this._pluginConfig.group_pad,
            includeZero: this._pluginConfig.include_zero,
            facetSplits,
            scratchBars: this._bars,
            scratchPosStack: this._posStackScratch,
            scratchNegStack: this._negStackScratch,
        });

        // `domain_mode: "expand"` post-build union — VALUE axes only
        // (`leftDomain`/`rightDomain` are the logical value domains,
        // orientation-agnostic, so this is Y for the Y-family and X for
        // X Bar). The category axis is NEVER expanded: it identifies
        // the data, and pinning a numeric/datetime `group_by` axis to
        // departed categories froze streaming charts on their full
        // history. Each call mutates the pipeline result in place so
        // the downstream assignments below (`_leftDomain`,
        // `_rightDomain`) automatically pick up the grown extent.
        // `"fit"` (or a fresh reset) leaves the result untouched and
        // clears the accumulators so the next toggle starts fresh.
        if (this._pluginConfig.domain_mode === "expand") {
            const axisSig = expandAxisSignature(result);
            if (this._expandedAxisSig !== axisSig) {
                this._expandedLeftDomain = null;
                this._expandedRightDomain = null;
                this._expandedFacetLeft = null;
                this._expandedFacetRight = null;
                this._expandedAxisSig = axisSig;
            }

            this._expandedLeftDomain = expandDomainInPlace(
                this._expandedLeftDomain,
                result.leftDomain,
            );

            if (result.rightDomain) {
                this._expandedRightDomain = expandDomainInPlace(
                    this._expandedRightDomain,
                    result.rightDomain,
                );
            }

            // Per-facet ranges grow the same way, each under its own
            // split label.
            this._expandedFacetLeft = result.facetLeftRanges
                ? expandFacetRangesInPlace(
                      this._expandedFacetLeft,
                      result.splitPrefixes,
                      result.facetLeftRanges,
                  )
                : null;
            this._expandedFacetRight = result.facetRightRanges
                ? expandFacetRangesInPlace(
                      this._expandedFacetRight,
                      result.splitPrefixes,
                      result.facetRightRanges,
                  )
                : null;
        } else {
            this._expandedLeftDomain = null;
            this._expandedRightDomain = null;
            this._expandedFacetLeft = null;
            this._expandedFacetRight = null;
            this._expandedAxisSig = null;
        }

        this._aggregates = result.aggregates;
        this._splitPrefixes = result.splitPrefixes;

        // Stamp AFTER the build so render always branches on the mode
        // the geometry was actually built for. A single "" prefix means
        // no real splits — facet mode degenerates to the single plot.
        this._facetActive = facetSplits && result.splitPrefixes.length > 1;
        this._ridgeline =
            !this._isHorizontal && isRidgeMode(this._pluginConfig.facet_mode);
        this._rowPaths = result.rowPaths;
        this._numCategories = result.numCategories;
        this._rowOffset = result.rowOffset;
        this._categoryAxisMode = result.axisMode.mode;
        this._numericCategoryDomain = result.numericCategoryDomain;
        this._categoryPositions = result.categoryPositions;

        // Rebase origin for the category axis. Pin to the domain min so
        // every bar/sample can be uploaded as `(xCenter - origin)` and
        // the f32 GPU pipeline never sees the full ~1.7e12 timestamp.
        // Non-numeric modes (categorical, no domain) leave origin at 0.
        this._categoryOrigin = result.numericCategoryDomain?.min ?? 0;
        this._series = result.series;
        this._bars = result.bars;
        this._posStackScratch = result.posStack;
        this._negStackScratch = result.negStack;
        this._samples = result.samples;

        // Pre-partition `_series` by glyph type once per build. Frame
        // paths read these directly instead of `_series.filter(...)`.
        // Single bucket-push pass over the source array — replaces
        // four `Array.filter` allocations with in-place `length = 0`
        // resets on the chart-owned arrays. Same total memory in
        // steady state, but skips three array-header allocations and
        // one redundant pass over `result.series` per data load.
        this._barSeries.length = 0;
        this._lineSeries.length = 0;
        this._scatterSeries.length = 0;
        this._areaSeries.length = 0;
        for (const s of result.series) {
            switch (s.chartType) {
                case "bar":
                    this._barSeries.push(s);
                    break;
                case "line":
                    this._lineSeries.push(s);
                    break;
                case "scatter":
                    this._scatterSeries.push(s);
                    break;
                case "area":
                    this._areaSeries.push(s);
                    break;
            }
        }

        // Cache the per-axis label string. Recomputing the dedupe-and-
        // join per frame allocated four arrays + a string, all stable
        // between data loads.
        this._primaryValueLabel = uniqueAggLabels(result.series, 0);
        this._altValueLabel = uniqueAggLabels(result.series, 1);

        // Paint-order runs: every series of an aggregate shares one
        // glyph type (`resolveChartType` is per-aggName), so sampling
        // the aggregate's first series suffices. MUST be computed
        // before `uploadBarInstances` below — the aggregate counting
        // sort publishes ranges the run passes draw from.
        this._glyphRuns.length = 0;
        {
            const P = Math.max(1, result.splitPrefixes.length);
            for (let k = 0; k < result.aggregates.length; k++) {
                const chartType = result.series[k * P].chartType;
                const last = this._glyphRuns[this._glyphRuns.length - 1];
                if (last && last.chartType === chartType) {
                    last.aggEnd = k;
                } else {
                    this._glyphRuns.push({ chartType, aggStart: k, aggEnd: k });
                }
            }
        }

        // Pre-build the record lookup index (catIdx * S + seriesId →
        // bar slot). Legacy code rebuilt this every frame inside
        // `drawAreas`. The index is derived purely from `_bars` and is
        // valid for the lifetime of this build.
        buildSlotIndex(this);

        // New bar records invalidate downstream caches — auto-fit extent,
        // legend layout (text widths can shift on series-set change),
        // palette + color upload (palette length changes), and persistent
        // glyph buffers (vertex data is rebuilt below). Also drop the
        // per-category extent identity so the bucket rebuilds on
        // next read.
        this._autoFitCache = null;
        this._facetAutoFitCaches.length = 0;
        this._legendCacheValid = false;
        this._paletteCache = null;
        this._paletteCacheKey = null;
        this._catExtentsHidden = null;
        this._lastUploadedColors = null;

        // Hover records index into `_bars` / `_series` and MUST NOT
        // survive a build that replaces them: bar-column capacity is
        // reused across builds, so a stale `_hoveredBarIdx` reads a
        // leftover `seriesId` past the new series set (and a retained
        // `_hoveredSample` carries one verbatim), crashing the tooltip
        // pass of the next present when the pointer rests over a glyph
        // through a host `restore`. The next mousemove re-hit-tests
        // against the new data.
        this._hoveredBarIdx = -1;
        this._hoveredSample = null;
        this._sampleValid = result.sampleValid;
        this._leftDomain = result.leftDomain;
        this._rightDomain = result.rightDomain;
        this._hasRightAxis = result.hasRightAxis;
        this._facetLeftRanges = result.facetLeftRanges;
        this._facetRightRanges = result.facetRightRanges;
        this._facetCatSpans = result.facetCatSpans;
        this._leftValueAxisMode = result.leftValueAxisMode;
        this._rightValueAxisMode = result.rightValueAxisMode;
        this._leftValueCategoryDomain = result.leftValueCategoryDomain;
        this._rightValueCategoryDomain = result.rightValueCategoryDomain;
        buildRidgeState(this);

        // Resolve the palette eagerly. Both `uploadBarInstances` (color
        // attribute) and `rebuildGlyphBuffers` (per-series RGB capture)
        // read `_series[i].color`, so the stamp has to happen first.
        ensurePalette(this);

        uploadBarInstances(this, glManager);

        invalidateGlyphBuffers(this);
        rebuildGlyphBuffers(this, glManager);

        this._tooltip.rehover();
        await this.requestRender(glManager);
    }

    _fullRender(glManager: WebGLContextManager): void {
        if (!this._program) {
            return;
        }

        this._glManager = glManager;
        renderBarFrame(this, glManager);
    }

    override setPluginConfig(cfg: PluginConfig): void {
        if (cfg.facet_mode !== this._pluginConfig.facet_mode) {
            this.resetExpandedDomain();
        }

        super.setPluginConfig(cfg);
    }

    override resetExpandedDomain(): void {
        this._expandedLeftDomain = null;
        this._expandedRightDomain = null;
        this._expandedFacetLeft = null;
        this._expandedFacetRight = null;
        this._expandedAxisSig = null;
    }

    /**
     * Facet cells can fit their own VALUE axis (when it is numeric)
     * and their own CATEGORY window. Only a facet-grid build has the
     * per-split extents — overlay, ridgeline and no-split frames
     * answer "neither". Canvas orientation: X Bar swaps the sides.
     */
    override facetAxisIndependence(): { x: boolean; y: boolean } {
        if (!this._facetActive || this._ridgeline) {
            return { x: false, y: false };
        }

        const axes = this.configuredFacetAxes();
        const value = this._facetLeftRanges !== null;
        const category = this._facetCatSpans !== null;
        return this._isHorizontal
            ? { x: axes.x && value, y: axes.y && category }
            : { x: axes.x && category, y: axes.y && value };
    }

    protected destroyInternal(): void {
        if (this._glManager) {
            const gl = this._glManager.gl;
            if (this._cornerBuffer) {
                gl.deleteBuffer(this._cornerBuffer);
            }

            destroyGlyphBuffers(this);
        }

        this._program = null;
        this._locations = null;
        this._cornerBuffer = null;
        this._facetActive = false;
        this._ridgeline = false;
        this._facetGrid = null;
        this._facetBarRanges = null;
        this._facetBarAggRanges = null;
        this._barAggRanges = null;
        this._glyphRuns.length = 0;
        this._bars = emptyBarColumns();
        this._series = [];
        this._barSeries = [];
        this._lineSeries = [];
        this._scatterSeries = [];
        this._areaSeries = [];
        this._slotOf = new Int32Array(0);
        this._slotReach = 0;
        this._ridgeDomain = null;
        this._ridgeMax = null;
        this._ridgeTicks = [];
        this._ridgeStack = null;
        this._ridgeFill = null;
        this._paletteCache = null;
        this._paletteCacheKey = null;
        this._lastUploadedColors = null;
        this._posStackScratch = null;
        this._negStackScratch = null;
        this._rowPaths = [];
        this._numCategories = 0;
        this._hiddenSeries.clear();
        this._hoveredBarIdx = -1;
        this._hoveredSample = null;
    }
}

/**
 * Index every `_bars` record by `catIdx * S + seriesId` into `chart._slotOf`, and record the bars' reach in `chart._slotReach`.
 */
function buildSlotIndex(chart: SeriesChart): void {
    const N = chart._numCategories;
    const S = chart._series.length;
    const size = N * S;
    if (chart._slotOf.length < size) {
        chart._slotOf = new Int32Array(size);
    }

    const slotOf = chart._slotOf;
    slotOf.fill(-1, 0, size);
    const bars = chart._bars;
    const positions = chart._categoryPositions;
    let reach = 0;
    for (let i = 0; i < bars.count; i++) {
        const c = bars.catIdx[i];
        if (c < 0 || c >= N) {
            continue;
        }

        slotOf[c * S + bars.seriesId[i]] = i;
        if (bars.chartType[i] === BAR_TYPE_BAR) {
            const center = positions ? positions[c] : c;
            const r = Math.abs(bars.xCenter[i] - center) + bars.halfWidth[i];
            if (r > reach) {
                reach = r;
            }
        }
    }

    chart._slotReach = reach;
}

/**
 * Build the ridge labels, baselines and per-ridge maxima of a ridge-mode build, or clear them (and the last ridge layout) for any other build.
 */
function buildRidgeState(chart: SeriesChart): void {
    chart._ridgeFill = null;
    if (!chart._ridgeline || !chart._facetActive) {
        chart._ridgeStack = null;
        chart._ridgeDomain = null;
        chart._ridgeMax = null;
        chart._ridgeTicks = [];
        return;
    }

    const prefixes = chart._splitPrefixes;
    const P = prefixes.length;
    const parts = prefixes.map((prefix) => prefix.split("|"));
    const L = parts.reduce((m, x) => Math.max(m, x.length), 1);
    const levels: CategoricalLevel[] = [];
    for (let l = 0; l < L; l++) {
        const dictionary: string[] = [];
        const lookup = new Map<string, number>();
        const indices = new Int32Array(P);
        const labels: string[] = new Array(P);
        for (let p = 0; p < P; p++) {
            const label = parts[p][l] ?? "";
            let d = lookup.get(label);
            if (d === undefined) {
                d = dictionary.length;
                dictionary.push(label);
                lookup.set(label, d);
            }

            indices[p] = d;
            labels[p] = label;
        }

        levels.push({
            labels,
            runs: buildGroupRuns(indices, dictionary, 0, P),
            maxLabelChars: maxDictLength(dictionary),
        });
    }

    const dims = chart._lastGroupBySplit
        ? [...chart._splitBy, chart._groupBy[chart._groupBy.length - 1]]
        : chart._splitBy;

    chart._ridgeDomain = { levels, numRows: P, levelLabels: dims.slice() };
    chart._ridgeTicks = Array.from({ length: P }, (_, p) => p);

    const max = new Float64Array(P);
    const bars = chart._bars;
    for (let i = 0; i < bars.count; i++) {
        const p = bars.seriesId[i] % P;
        const hi = bars.y0[i] > bars.y1[i] ? bars.y0[i] : bars.y1[i];
        if (hi > max[p]) {
            max[p] = hi;
        }
    }

    const N = chart._numCategories;
    const S = chart._series.length;
    const samples = chart._samples;
    const valid = chart._sampleValid;
    for (const group of [chart._lineSeries, chart._scatterSeries]) {
        for (const s of group) {
            for (let c = 0; c < N; c++) {
                const idx = c * S + s.seriesId;
                if (
                    (valid[idx >> 3] >> (idx & 7)) & 1 &&
                    samples[idx] > max[s.splitIdx]
                ) {
                    max[s.splitIdx] = samples[idx];
                }
            }
        }
    }

    chart._ridgeMax = max;
}

/**
 * Dedupe + join the aggregate names for series on a given axis. Stable
 * across pan/zoom — caches on the chart so the legacy O(S²) `indexOf`-
 * based dedupe doesn't run per frame.
 */
function uniqueAggLabels(series: SeriesInfo[], axis: 0 | 1): string {
    const seen = new Set<string>();
    const ordered: string[] = [];
    for (const s of series) {
        if (s.axis !== axis) {
            continue;
        }

        if (seen.has(s.aggName)) {
            continue;
        }

        seen.add(s.aggName);
        ordered.push(s.aggName);
    }

    return ordered.join(", ");
}

/**
 * Per-aggregate axis-partition signature for the `domain_mode:
 * "expand"` accumulators. Invariant: every series of an aggregate
 * shares one axis side (both axis-override loops in the build pipeline
 * assign by `aggIdx`), so sampling the aggregate's first series
 * suffices. NUL-joined — aggregate names may contain any printable
 * separator.
 */
function expandAxisSignature(result: SeriesPipelineResult): string {
    const P = Math.max(1, result.splitPrefixes.length);
    const parts: string[] = [];
    for (let k = 0; k < result.aggregates.length; k++) {
        parts.push(`${result.aggregates[k]}:${result.series[k * P].axis}`);
    }

    return parts.join("\u0000");
}

/**
 * Resolve the per-series palette and stamp it onto `_series[i].color`.
 * Cached on `_paletteCache` keyed by reference identity of the theme
 * inputs + resolved color count — only `restyle()` (which clears
 * `_paletteCache` via `invalidateTheme`) or a data load (which clears
 * it explicitly) forces re-resolution.
 *
 * Facet-grid mode colors by AGGREGATE, not by (agg × split) series:
 * the facet is the axis of splitting, so aggregate `k` renders the
 * same color in every facet and the legend lists aggregates once.
 * Overlay mode keeps the per-series palette (splits are distinguished
 * by color there). `_facetActive` only changes at build time, which
 * clears the cache, so the stamp mode can't go stale.
 *
 * Returns true when the cache changed (caller invalidates color upload).
 */
export function ensurePalette(chart: SeriesChart): boolean {
    const theme = chart._resolveTheme();
    const seriesPalette = theme.seriesPalette;
    const gradientStops = theme.gradientStops;
    const columnsConfig = chart._columnsConfig;
    const paletteCount = chart._facetActive
        ? Math.max(1, chart._aggregates.length)
        : chart._series.length;

    const key = chart._paletteCacheKey;
    if (
        chart._paletteCache &&
        key &&
        key.seriesPalette === seriesPalette &&
        key.gradientStops === gradientStops &&
        key.seriesLength === paletteCount &&
        key.columnsConfig === columnsConfig
    ) {
        return false;
    }

    const palette = resolvePaletteCached(
        seriesPalette,
        gradientStops,
        paletteCount,
    );
    chart._paletteCache = palette;
    chart._paletteCacheKey = {
        seriesPalette,
        gradientStops,
        seriesLength: paletteCount,
        columnsConfig,
    };

    const ridges = chart._ridgeline && chart._facetActive;
    for (let i = 0; i < chart._series.length; i++) {
        const series = chart._series[i];
        const themed = chart._facetActive ? palette[series.aggIdx] : palette[i];
        series.color = ridges
            ? resolveRidgeColor(
                  series,
                  chart._splitPrefixes.length,
                  themed,
                  theme,
                  columnsConfig,
              )
            : (resolveSeriesColorOverride(
                  series,
                  chart._facetActive,
                  columnsConfig,
              ) ?? themed);
    }

    return true;
}

/**
 * Module-local indirection so `series.ts` can call into the palette
 * resolver without pulling the entire `series-render.ts` import graph
 * into its file scope. Re-exported through `series-render.ts`.
 */
function resolvePaletteCached(
    seriesPalette: [number, number, number][],
    gradientStops: import("../../theme/gradient.ts").GradientStop[],
    seriesLength: number,
): [number, number, number][] {
    return resolvePalette(seriesPalette, gradientStops, seriesLength);
}

/**
 * Tear down per-glyph GPU resources. Each glyph instance owns its own
 * program cache + persistent buffers and frees both in `destroy`.
 */
function destroyGlyphBuffers(chart: SeriesChart): void {
    chart._glyphs.lines.destroy(chart);
    chart._glyphs.scatter.destroy(chart);
    chart._glyphs.areas.destroy(chart);
}

/**
 * Horizontal bar chart — numeric X, categorical Y.
 */
export class XBarChart extends SeriesChart {
    constructor() {
        super("horizontal");
    }
}
