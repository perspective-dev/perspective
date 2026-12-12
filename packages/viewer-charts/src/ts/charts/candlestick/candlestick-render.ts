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

import type { WebGLContextManager } from "../../webgl/context-manager.ts";
import type {
    CandlestickChart,
    CandlestickAutoFitCache,
} from "./candlestick.ts";
import { PlotLayout } from "../../layout/plot-layout.ts";
import { sampleGradient } from "../../theme/gradient.ts";
import {
    clearAndSetupFrame,
    renderInPlotFrame,
    withScissor,
} from "../../webgl/plot-frame.ts";
import { renderCanvasTooltip } from "../../interaction/tooltip-controller.ts";
import { tooltipStyleOf } from "../../interaction/tooltip-grid.ts";
import {
    renderAxisHoverIndicators,
    type AxisIndicator,
} from "../../interaction/axis-indicators.ts";
import { computeNiceTicks, stepTickFormatter } from "../../layout/ticks.ts";
import {
    renderOuterXAxis,
    renderOuterYAxis,
    type AxisDomain,
} from "../../axis/numeric-axis.ts";
import {
    renderBarAxesChrome,
    renderBarGridlines,
    renderBarGridlinesCell,
    type BarCategoryAxis,
} from "../../axis/bar-axis.ts";
import {
    measureCategoricalAxisHeight,
    renderCategoricalXTicks,
    type CategoricalDomain,
} from "../../axis/categorical-axis.ts";
import {
    bottomRowLayouts,
    buildFacetGrid,
    leftColumnLayouts,
} from "../../layout/facet-grid.ts";
import { drawFacetTitle } from "../../axis/facet-chrome.ts";
import { getScaledContext, initCanvas } from "../../axis/canvas.ts";
import {
    buildCandlestickTooltipLines,
    candleCategoryText,
} from "./candlestick-interact.ts";
import { anchorSlot } from "./candlestick-build.ts";
import { boxSeriesPalette } from "./glyphs/draw-boxes.ts";
import {
    legendAutoFit,
    renderCategoricalLegend,
    renderCategoricalLegendAt,
    type LegendPaintView,
} from "../../axis/legend.ts";
import {
    legendRightGutter,
    resolveLegendMode,
} from "../../interaction/legend-controller.ts";
import {
    computeVisibleExtent,
    type VisibleExtent,
} from "../common/visible-extent.ts";

/**
 * Resolve up/down body colors from `theme.gradientStops`. Cached on the
 * chart via `_upDownColorKey` (reference identity of the stops array)
 * — only `restyle()` (which clears the theme cache via
 * `invalidateTheme`) or a data load with a fresh theme triggers
 * resampling. Legacy code re-sampled every frame.
 */
export function ensureUpDownColors(chart: CandlestickChart): void {
    const theme = chart._resolveTheme();
    const stops = theme.gradientStops;
    if (chart._upDownColorKey === stops) {
        return;
    }

    const upSample = sampleGradient(stops, 1.0);
    const downSample = sampleGradient(stops, 0.0);
    chart._upColor = [upSample[0], upSample[1], upSample[2]];
    chart._downColor = [downSample[0], downSample[1], downSample[2]];
    chart._upDownColorKey = stops;
}

/**
 * Drop persistent body / wick / OHLC vertex buffers. Subsequent draws
 * no-op until the next {@link rebuildGlyphBuffers} call.
 */
export function invalidateGlyphBuffers(chart: CandlestickChart): void {
    activeGlyph(chart).invalidateBuffers(chart);
}

/**
 * Rebuild the persistent body / wick / OHLC vertex buffers. Reads
 * `_candles` (columnar) plus the cached `_upColor` / `_downColor` to
 * populate the GPU buffers exactly once per data load. Subsequent pan/
 * zoom redraws bind + dispatch with no uploads.
 */
export function rebuildGlyphBuffers(
    chart: CandlestickChart,
    glManager: WebGLContextManager,
): void {
    activeGlyph(chart).rebuildBuffers(chart, glManager);
}

function activeGlyph(chart: CandlestickChart) {
    switch (chart._defaultChartType) {
        case "ohlc":
            return chart._glyphs.ohlc;
        case "box":
            return chart._glyphs.box;
        default:
            return chart._glyphs.bodyWick;
    }
}

function legendSeriesCount(chart: CandlestickChart): number {
    return chart._defaultChartType === "box" &&
        !chart._facetActive &&
        chart._series.length > 1
        ? chart._series.length
        : 0;
}

/**
 * The layout candle `i` renders in: its split's facet cell in a faceted frame, the single plot otherwise.
 */
export function layoutForCandle(
    chart: CandlestickChart,
    i: number,
): PlotLayout | null {
    if (chart._facetGrid) {
        return (
            chart._facetGrid.cells[chart._candles.splitIdx[i]]?.layout ?? null
        );
    }

    return chart._lastLayout;
}

export function renderCandlestickFrame(
    chart: CandlestickChart,
    glManager: WebGLContextManager,
): void {
    const gl = glManager.gl;
    const dpr = glManager.dpr;
    const cssWidth = gl.canvas.width / dpr;
    const cssHeight = gl.canvas.height / dpr;
    if (cssWidth <= 0 || cssHeight <= 0) {
        return;
    }

    if (chart._numCategories === 0) {
        return;
    }

    const theme = chart._resolveTheme();

    // Up/down colors sampled at the extremes of the theme gradient.
    // Cached on the chart — `ensureUpDownColors` is a no-op when the
    // gradient-stops reference matches the previous call. `restyle()`
    // clears the cache via `invalidateTheme`, and the data-load path
    // refreshes it before rebuilding glyph buffers.
    ensureUpDownColors(chart);

    const numericCat = chart._categoryAxisMode === "numeric";
    const xDomainMin = numericCat ? chart._numericCategoryDomain!.min : -0.5;
    const xDomainMax = numericCat
        ? chart._numericCategoryDomain!.max
        : chart._numCategories - 0.5;
    if (chart._zoomController) {
        chart._zoomController.setBaseDomain(
            xDomainMin,
            xDomainMax,
            chart._yDomain.min,
            chart._yDomain.max,
        );
    }

    const vis = chart._zoomController
        ? chart._zoomController.getVisibleDomain()
        : {
              xMin: xDomainMin,
              xMax: xDomainMax,
              yMin: chart._yDomain.min,
              yMax: chart._yDomain.max,
          };

    // Auto-fit the price axis to the visible X window. Skipped when X
    // is at default zoom (the refit equals `_yDomain` there and would
    // only churn baselines) — Y-axis pan/zoom alone shouldn't trigger
    // an X-window refit.
    if (
        chart._autoFitValue &&
        chart._zoomController &&
        !chart._zoomController.isXDefault()
    ) {
        const fit = computeVisibleCandleExtent(chart, vis.xMin, vis.xMax);
        if (fit.hasFit) {
            vis.yMin = fit.min;
            vis.yMax = fit.max;
        }
    }

    if (chart._facetActive && chart._splitPrefixes.length > 1) {
        renderFacetedCandlestickFrame(chart, glManager, vis);
        return;
    }

    chart._facetGrid = null;

    const hasXLabel = chart._groupBy.length > 0;
    const legendEntries = legendSeriesCount(chart);
    const rightExtra = legendRightGutter(
        chart._pluginConfig,
        legendEntries > 0,
        80,
        legendEntries,
    );

    const provisionalDomain: CategoricalDomain = {
        levels: chart._rowPaths,
        numRows: chart._numCategories,
        levelLabels: chart._groupBy.slice(),
    };

    let layout: PlotLayout;
    if (numericCat) {
        layout = new PlotLayout(cssWidth, cssHeight, {
            hasXLabel,
            hasYLabel: true,
            hasLegend: false,
            bottomExtra: 24,
            rightExtra,
        });
    } else {
        const estLeft = 55 + 16;
        const estRight = rightExtra;
        const estPlotWidth = Math.max(1, cssWidth - estLeft - estRight);
        const bottomExtra = measureCategoricalAxisHeight(
            provisionalDomain,
            estPlotWidth,
        );
        layout = new PlotLayout(cssWidth, cssHeight, {
            hasXLabel,
            hasYLabel: true,
            hasLegend: false,
            bottomExtra,
            rightExtra,
        });
    }

    chart._lastLayout = layout;
    if (chart._zoomController) {
        chart._zoomController.updateLayout(layout);
    }

    const projection = layout.buildProjectionMatrix(
        vis.xMin,
        vis.xMax,
        vis.yMin,
        vis.yMax,
        "y",
        undefined,
        undefined,
        chart._categoryOrigin,
        0,
    );

    const yTicks = computeNiceTicks(vis.yMin, vis.yMax, 6);
    const catTicks = numericCat
        ? computeNiceTicks(vis.xMin, vis.xMax, 6)
        : null;

    const slots = chart._slots;
    const yLabel = chart._columnSlots[anchorSlot(slots)] || "";

    const xDomain: CategoricalDomain = provisionalDomain;
    const yDomain: AxisDomain = {
        min: vis.yMin,
        max: vis.yMax,
        label: yLabel,
    };

    if (chart._gridlineCanvas) {
        renderBarGridlines(
            chart._gridlineCanvas,
            layout,
            yTicks,
            catTicks ?? xDomain,
            theme,
            glManager.dpr,
        );
    }

    renderInPlotFrame(gl, layout, glManager.dpr, () => {
        activeGlyph(chart).draw(chart, gl, glManager, projection);
    });

    chart._lastXDomain = xDomain;
    chart._lastYDomain = yDomain;
    chart._lastYTicks = yTicks;
    chart._lastCatTicks = catTicks;
    // Deferred past the GPU fence (see `_defer2D`) so the chrome canvas
    // doesn't present ahead of the GL glyphs on resize. Reads the
    // `_last*` frame state set above.
    chart._defer2D(() => renderCandlestickChromeOverlay(chart));
}

function renderFacetedCandlestickFrame(
    chart: CandlestickChart,
    glManager: WebGLContextManager,
    vis: { xMin: number; xMax: number; yMin: number; yMax: number },
): void {
    const gl = glManager.gl;
    const dpr = glManager.dpr;
    const theme = chart._resolveTheme();
    const numericCat = chart._categoryAxisMode === "numeric";
    const grid = buildFacetGrid(chart._splitPrefixes, {
        cssWidth: gl.canvas.width / dpr,
        cssHeight: gl.canvas.height / dpr,
        xAxis: numericCat ? "outer" : "cell",
        yAxis: "outer",
        hasXLabel: chart._groupBy.length > 0,
        hasYLabel: true,
        gap: chart._facetConfig.facet_padding,
    });

    chart._facetGrid = grid;
    chart._lastLayout = grid.cells[0]?.layout ?? null;
    if (!chart._lastLayout) {
        return;
    }

    chart.syncFacetZoomLayouts(grid.cells);

    const yTicks = computeNiceTicks(vis.yMin, vis.yMax, 6);
    const catTicks = numericCat
        ? computeNiceTicks(vis.xMin, vis.xMax, 6)
        : null;

    const xDomain: CategoricalDomain = {
        levels: chart._rowPaths,
        numRows: chart._numCategories,
        levelLabels: chart._groupBy.slice(),
    };

    const sampleLayout = chart._lastLayout;
    const gridlineCanvas = chart._gridlineCanvas;
    if (gridlineCanvas) {
        chart._defer2D(() => initCanvas(gridlineCanvas, sampleLayout, dpr));
    }

    clearAndSetupFrame(gl);
    for (let p = 0; p < grid.cells.length; p++) {
        const layout = grid.cells[p].layout;
        const projection = layout.buildProjectionMatrix(
            vis.xMin,
            vis.xMax,
            vis.yMin,
            vis.yMax,
            "y",
            undefined,
            undefined,
            chart._categoryOrigin,
            0,
        );

        if (gridlineCanvas) {
            chart._defer2D(() =>
                renderBarGridlinesCell(
                    gridlineCanvas,
                    layout,
                    yTicks,
                    catTicks ?? xDomain,
                    theme,
                    dpr,
                    false,
                ),
            );
        }

        withScissor(gl, layout, dpr, () => {
            activeGlyph(chart).draw(chart, gl, glManager, projection, p);
        });
    }

    chart._lastXDomain = xDomain;
    chart._lastYDomain = {
        min: vis.yMin,
        max: vis.yMax,
        label: chart._columnSlots[anchorSlot(chart._slots)] || "",
    };
    chart._lastYTicks = yTicks;
    chart._lastCatTicks = catTicks;
    chart._defer2D(() => renderCandlestickChromeOverlay(chart));
}

/**
 * Draw axes chrome + (optional) tooltip onto the overlay canvas.
 */
export function renderCandlestickChromeOverlay(chart: CandlestickChart): void {
    if (chart._facetGrid) {
        paintFacetedChromeOverlay(chart);
    } else {
        paintCandlestickChromeOverlay(chart);
    }

    chart.presentOverlay();
}

function paintFacetedChromeOverlay(chart: CandlestickChart): void {
    const grid = chart._facetGrid;
    const canvas = chart._chromeCanvas;
    const valueDomain = chart._lastYDomain;
    const valueTicks = chart._lastYTicks;
    if (!grid || !canvas || !chart._lastLayout || !valueDomain || !valueTicks) {
        return;
    }

    const theme = chart._resolveTheme();
    const dpr = chart._glManager?.dpr ?? 1;
    if (!initCanvas(canvas, chart._lastLayout, dpr)) {
        return;
    }

    const numericDomain = chart._numericCategoryDomain;
    const catTicks = chart._lastCatTicks;
    const numericCat =
        chart._categoryAxisMode === "numeric" &&
        numericDomain !== null &&
        catTicks !== null;

    const catDomain = chart._lastXDomain;
    const hasCatLabel = chart._groupBy.length > 0;
    for (const cell of grid.cells) {
        const ctx = getScaledContext(canvas, dpr);
        if (!ctx) {
            continue;
        }

        const plot = cell.layout.plotRect;
        ctx.strokeStyle = theme.axisLineColor;
        ctx.lineWidth = theme.axisLineWidth;
        ctx.beginPath();
        ctx.moveTo(plot.x, plot.y);
        ctx.lineTo(plot.x, plot.y + plot.height);
        ctx.lineTo(plot.x + plot.width, plot.y + plot.height);
        ctx.stroke();

        if (!numericCat && catDomain) {
            renderCategoricalXTicks(ctx, cell.layout, catDomain, theme);
        }

        if (cell.titleRect) {
            drawFacetTitle(canvas, cell.label, cell.titleRect, theme, dpr);
        }
    }

    if (numericCat && grid.outerXAxisRect) {
        renderOuterXAxis(
            canvas,
            grid.outerXAxisRect,
            {
                min: numericDomain.min,
                max: numericDomain.max,
                isDate: numericDomain.isDate,
                label: numericDomain.label,
                dateModifiers: numericDomain.dateModifiers,
            },
            catTicks,
            bottomRowLayouts(grid),
            theme,
            hasCatLabel,
            dpr,
            chart.getColumnFormatter(chart._groupBy[0], "tick"),
        );
    }

    if (grid.outerYAxisRect) {
        renderOuterYAxis(
            canvas,
            grid.outerYAxisRect,
            valueDomain,
            valueTicks,
            leftColumnLayouts(grid),
            theme,
            true,
            dpr,
            chart.getColumnFormatter(
                chart._columnSlots[anchorSlot(chart._slots)],
                "tick",
            ),
        );
    }

    chart._legend.clearPainted();
    if (chart._hoveredIdx >= 0 && chart._hoveredIdx < chart._candles.count) {
        renderCandlestickTooltip(chart);
    }
}

function paintCandlestickChromeOverlay(chart: CandlestickChart): void {
    if (
        !chart._chromeCanvas ||
        !chart._lastLayout ||
        !chart._lastYDomain ||
        !chart._lastYTicks
    ) {
        return;
    }

    const theme = chart._resolveTheme();
    let catAxis: BarCategoryAxis;
    if (
        chart._categoryAxisMode === "numeric" &&
        chart._numericCategoryDomain &&
        chart._lastCatTicks
    ) {
        catAxis = {
            mode: "numeric",
            domain: {
                min: chart._numericCategoryDomain.min,
                max: chart._numericCategoryDomain.max,
                isDate: chart._numericCategoryDomain.isDate,
                label: chart._numericCategoryDomain.label,
                dateModifiers: chart._numericCategoryDomain.dateModifiers,
            },
            ticks: chart._lastCatTicks,
        };
    } else if (chart._lastXDomain) {
        catAxis = { mode: "category", domain: chart._lastXDomain };
    } else {
        return;
    }

    // OHLC value axis: all four price columns share the value axis;
    // pick the first available (Open is always present, the rest can
    // be null per `candlestick-build.ts`).
    const slots = chart._slots;
    const valueColumn =
        chart._columnSlots[anchorSlot(slots)] ??
        chart._columnSlots[slots.open] ??
        chart._columnSlots[slots.close] ??
        chart._columnSlots[slots.high] ??
        chart._columnSlots[slots.low];
    const xColumn = chart._groupBy[0];
    renderBarAxesChrome(
        chart._chromeCanvas,
        catAxis,
        {
            mode: "numeric",
            domain: chart._lastYDomain,
            ticks: chart._lastYTicks,
        },
        chart._lastLayout,
        theme,
        chart._glManager?.dpr ?? 1,
        undefined,
        false,
        {
            value: chart.getColumnFormatter(valueColumn, "tick"),
            category: chart.getColumnFormatter(xColumn, "tick"),
        },
    );

    paintSeriesLegend(chart);

    if (chart._hoveredIdx >= 0 && chart._hoveredIdx < chart._candles.count) {
        renderCandlestickTooltip(chart);
    }
}

function paintSeriesLegend(chart: CandlestickChart): void {
    const entries = legendSeriesCount(chart);
    const mode = resolveLegendMode(chart._pluginConfig, entries);
    const canvas = chart._chromeCanvas;
    const layout = chart._lastLayout;
    if (entries === 0 || mode === "none" || !canvas || !layout) {
        chart._legend.clearPainted();
        return;
    }

    const theme = chart._resolveTheme();
    const palette = boxSeriesPalette(chart);
    const title = chart._splitBy.join(" / ") || undefined;
    const labels = new Map<string, number>();
    for (const series of chart._series) {
        labels.set(series.label, series.seriesId);
    }

    const view: LegendPaintView = {
        mode,
        legend: chart._legend,
        title,
        opacity: chart._pluginConfig.legend_opacity,
    };

    if (mode === "floating") {
        const box = chart._legend.floatingBox(
            chart._pluginConfig,
            layout.cssWidth,
            layout.cssHeight,
            legendAutoFit(canvas, theme, entries, () => labels.keys(), {
                title,
            }),
        );
        renderCategoricalLegendAt(canvas, box, labels, palette, theme, view);
    } else {
        renderCategoricalLegend(canvas, layout, labels, palette, theme, view);
    }
}

function renderCandlestickTooltip(chart: CandlestickChart): void {
    if (!chart._chromeCanvas) {
        return;
    }

    const i = chart._hoveredIdx;
    const candles = chart._candles;
    if (i < 0 || i >= candles.count) {
        return;
    }

    const layout = layoutForCandle(chart, i);
    if (!layout) {
        return;
    }

    const xCenter = candles.xCenter[i];
    const yMid = (candles.high[i] + candles.low[i]) / 2;
    const pos = layout.dataToPixel(xCenter, yMid);
    const lines = buildCandlestickTooltipLines(chart, i);
    const theme = chart._resolveTheme();
    const dpr = chart._glManager?.dpr ?? 1;

    const slots = chart._slots;
    let valueColumn = chart._columnSlots[slots.close];
    let value = candles.close[i];
    if (slots.mid >= 0) {
        valueColumn = chart._columnSlots[slots.mid];
        value = candles.mid[i];
    } else if (valueColumn == null || !Number.isFinite(value)) {
        valueColumn =
            chart._columnSlots[slots.open] ??
            chart._columnSlots[slots.high] ??
            chart._columnSlots[slots.low];
        value = candles.open[i];
    }

    const datumPos = layout.dataToPixel(xCenter, value);
    const indicators: AxisIndicator[] = [];

    let categoryText: string;
    if (
        chart._categoryAxisMode === "numeric" &&
        chart._numericCategoryDomain &&
        chart._categoryPositions
    ) {
        const catFmt =
            chart.getColumnFormatter(chart._groupBy[0], "tick") ??
            stepTickFormatter(
                chart._numericCategoryDomain.isDate,
                chart._lastCatTicks,
                chart._numericCategoryDomain.dateModifiers,
            );
        categoryText = catFmt(chart._categoryPositions[candles.catIdx[i]]);
    } else {
        categoryText = candleCategoryText(chart, candles.catIdx[i]);
    }

    if (categoryText !== "") {
        indicators.push({
            side: "bottom",
            px: datumPos.px,
            py: datumPos.py,
            text: categoryText,
        });
    }

    if (Number.isFinite(value)) {
        const valueFmt =
            chart.getColumnFormatter(valueColumn, "tick") ??
            stepTickFormatter(chart._lastYDomain?.isDate, chart._lastYTicks);
        indicators.push({
            side: "left",
            px: datumPos.px,
            py: datumPos.py,
            text: valueFmt(value),
        });
    }

    renderAxisHoverIndicators(
        chart._chromeCanvas,
        layout,
        theme,
        dpr,
        indicators,
        chart._pluginConfig.tooltip_opacity,
    );

    renderCanvasTooltip(chart._chromeCanvas, pos, lines, layout, theme, dpr, {
        ...tooltipStyleOf(chart._pluginConfig),
        crosshair: false,
        highlightRadius: 0,
    });
}

/**
 * Price extent over candles whose `xCenter` falls inside
 * `[visXMin, visXMax]`. Uses `low`/`high` (not `open`/`close`) so the
 * wick stays inside the plot at any zoom. Cached on
 * `chart._autoFitCache`; hover-only redraws hit the cache.
 *
 * Cache lifetime: reset on data upload ([candlestick.ts]
 * `uploadAndRender`).
 */
function computeVisibleCandleExtent(
    chart: CandlestickChart,
    visXMin: number,
    visXMax: number,
): VisibleExtent {
    const cache = chart._autoFitCache;
    if (cache && cache.xMin === visXMin && cache.xMax === visXMax) {
        return cache;
    }

    const next = cache ?? newCandlestickAutoFitCache();
    next.xMin = visXMin;
    next.xMax = visXMax;

    // Walk the columnar storage directly; the legacy form built a
    // closure adapter per call, defeating monomorphism in
    // `computeVisibleExtent`.
    const candles = chart._candles;
    let lo = Infinity;
    let hi = -Infinity;
    let hasFit = false;
    const xC = candles.xCenter;
    const lows = candles.low;
    const highs = candles.high;
    const mids = chart._slots.mid >= 0 ? candles.mid : null;
    for (let j = 0; j < candles.count; j++) {
        const cx = xC[j];
        if (cx < visXMin || cx > visXMax) {
            continue;
        }

        if (lows[j] < lo) {
            lo = lows[j];
        }

        if (highs[j] > hi) {
            hi = highs[j];
        }

        if (mids) {
            lo = Math.min(lo, mids[j], candles.open[j], candles.close[j]);
            hi = Math.max(hi, mids[j], candles.open[j], candles.close[j]);
        }

        hasFit = true;
    }

    if (mids && hasFit && lo === hi) {
        const pad = Math.max(Math.abs(lo), 1) * 0.05;
        lo -= pad;
        hi += pad;
    }

    next.min = hasFit ? lo : 0;
    next.max = hasFit ? hi : 1;
    next.hasFit = hasFit;
    chart._autoFitCache = next;

    // Reference suppression — `computeVisibleExtent` retained for the
    // shared common helper but no longer used in this fast path.
    void computeVisibleExtent;
    return next;
}

function newCandlestickAutoFitCache(): CandlestickAutoFitCache {
    return { xMin: 0, xMax: 0, min: 0, max: 1, hasFit: false };
}
