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

import type { Canvas2D } from "../canvas-types.ts";
import { drawFacetTitle } from "../../axis/facet-chrome.ts";
import type { WebGLContextManager } from "../../webgl/context-manager.ts";
import type { CartesianChart } from "./cartesian.ts";
import { PlotLayout } from "../../layout/plot-layout.ts";
import {
    buildFacetGrid,
    bottomRowLayouts,
    leftColumnLayouts,
    type FacetGrid,
} from "../../layout/facet-grid.ts";
import {
    resolveFacetBase,
    type FacetDomain,
    type FacetFrame,
} from "../../layout/facet-axes.ts";
import { type Theme } from "../../theme/theme.ts";
import { resolvePalette } from "../../theme/palette.ts";
import { paletteToStops } from "../../theme/gradient.ts";
import {
    renderInPlotFrame,
    clearAndSetupFrame,
    withScissor,
} from "../../webgl/plot-frame.ts";
import { ensureGradientTexture } from "../../webgl/gradient-texture.ts";
import { renderCanvasTooltip } from "../../interaction/tooltip-controller.ts";
import { tooltipStyleOf } from "../../interaction/tooltip-grid.ts";
import {
    renderAxisHoverIndicators,
    type AxisIndicator,
} from "../../interaction/axis-indicators.ts";
import {
    computeTicks,
    renderGridlines,
    renderCellXAxis,
    renderCellYAxis,
    renderOuterXAxis,
    renderOuterYAxis,
    type AxisDomain,
} from "../../axis/numeric-axis.ts";
import { initCanvas, getScaledContext } from "../../axis/canvas.ts";
import { computeMapDegreeTicks } from "../../axis/map-ticks.ts";
import { mercatorToLonLat } from "../../map/mercator.ts";
import { stepTickFormatter } from "../../layout/ticks.ts";
import {
    type CategoricalDomain,
    type CategoricalLevel,
    measureCategoricalAxisHeight,
    measureCategoricalAxisWidth,
    renderCategoricalXTicks,
    renderCategoricalYTicks,
} from "../../axis/categorical-axis.ts";
import {
    renderLegend,
    renderLegendAt,
    renderCategoricalLegend,
    renderCategoricalLegendAt,
    legendAutoFit,
    gradientLegendAutoFit,
    type LegendPaintView,
} from "../../axis/legend.ts";
import {
    legendRightGutter,
    legendSidebarWidth,
    resolveLegendMode,
    type LegendAutoFit,
} from "../../interaction/legend-controller.ts";

/**
 * NaN guard: `_xOrigin`/`_yOrigin` start as NaN before the first valid sample.
 */
function rebaseOrigin(o: number): number {
    return isNaN(o) ? 0 : o;
}

/**
 * Legend entry count for `legend_mode: "auto"` resolution: the
 * categorical swatch count when a string color column is wired, `0`
 * for continuous gradient legends (no entry list — always compact).
 */
function legendEntryCount(chart: CartesianChart): number {
    return chart._colorIsString ? chart._uniqueColorLabels.size : 0;
}

/**
 * Content measurements for a `legend_size_mode: "auto"` floating panel.
 * Categorical legends hug their label list; gradient legends have no
 * rows and hug their tick labels instead.
 */
function legendFit(chart: CartesianChart, theme: Theme): LegendAutoFit {
    const title = chart._colorName ?? undefined;
    if (chart._colorIsString) {
        return legendAutoFit(
            chart._chromeCanvas,
            theme,
            chart._uniqueColorLabels.size,
            () => chart._uniqueColorLabels.keys(),
            { title },
        );
    }

    return gradientLegendAutoFit(
        chart._chromeCanvas,
        theme,
        { min: chart._colorMin, max: chart._colorMax },
        chart._colorName
            ? chart.getColumnFormatter(chart._colorName, "value")
            : undefined,
        title,
    );
}

/**
 * Full-frame render: gridlines → glyph draw inside the plot-frame
 * scissor → chrome overlay (axes + legend + tooltip).
 *
 * Branches on `_facetConfig.facet_mode`:
 *
 *   - `"overlay"` (legacy): a single plot rect; all split series are
 *     drawn together, distinguished by color. This is the pre-facet
 *     behavior, preserved for manual opt-in via `plugin_config.facet_mode`.
 *   - `"grid"` (default): when splits are present, `_splitGroups` laid
 *     out as a grid of sub-plots by {@link buildFacetGrid}. When splits
 *     are absent, falls through to the single-plot path — identical to
 *     the `"overlay"` case with 0 splits, so the non-split render path
 *     is byte-for-byte unchanged from before this feature.
 */
export function renderCartesianFrame(
    chart: CartesianChart,
    glManager: WebGLContextManager,
): void {
    const gl = glManager.gl;
    const dpr = glManager.dpr;
    const cssWidth = gl.canvas.width / dpr;
    const cssHeight = gl.canvas.height / dpr;
    if (cssWidth <= 0 || cssHeight <= 0) {
        return;
    }

    const hasSplits = chart._splitGroups.length > 0;
    const facetMode = chart._facetConfig.facet_mode;
    const useGrid = hasSplits && facetMode === "grid";

    chart.computeEffectiveFacetFlags();

    // Legend appears only when the user wired a color column with a
    // non-degenerate range. `split_by` alone no longer forces a
    // legend — faceting is the axis of splitting, not coloring.
    const hasColorCol =
        chart._colorName !== "" && chart._colorMin < chart._colorMax;

    // Overall domain = current viewport in shared-zoom mode, full data
    // extents in independent-zoom mode (each facet consults its own
    // controller inside `renderFacetedFrame`).
    const independent =
        useGrid && chart._facetConfig.zoom_mode === "independent";
    let domain: { xMin: number; xMax: number; yMin: number; yMax: number };
    if (chart._zoomController && !independent) {
        domain = chart._zoomController.getVisibleDomain();
    } else {
        domain = {
            xMin: chart._xMin,
            xMax: chart._xMax,
            yMin: chart._yMin,
            yMax: chart._yMax,
        };
    }

    if (!isFinite(domain.xMin) || !isFinite(domain.yMin)) {
        return;
    }

    const theme = chart._resolveTheme();
    const seriesPalette = theme.seriesPalette;

    const xType = chart._columnTypes[chart._xLabel] || "";
    const yType = chart._columnTypes[chart._yLabel] || "";
    const xIsDate = xType === "date" || xType === "datetime";
    const yIsDate = yType === "date" || yType === "datetime";

    // Prepare the shared gradient LUT once (used by all facets).
    //
    // Three color sources map to three LUT types:
    //   - split_by or string color column → multi-entry series palette
    //     keyed by `_uniqueColorLabels.size`.
    //   - no color source at all          → single-entry series palette
    //     (`palette[0]`). Points are stored with `a_color_value = 0.5`
    //     in the build; a 1-color LUT returns the same RGB for every
    //     sample so the default value is harmless.
    //   - numeric color column            → continuous theme gradient.
    // Categorical only when a string color column was wired —
    // `split_by` alone no longer implies categorical coloring.
    const isCategorical = chart._colorIsString;
    const hasNoColorSource = !isCategorical && !chart._colorName;
    let lutStops = theme.gradientStops;
    if (isCategorical || hasNoColorSource) {
        const labelCount = hasNoColorSource
            ? Math.max(1, chart._splitGroups.length)
            : Math.max(1, chart._uniqueColorLabels.size);

        // Cache key carries the `seriesPalette` reference (changes per
        // theme — `_resolveTheme` returns a fresh `Theme` after
        // `invalidateTheme()`) plus `labelCount`. Reference compare
        // catches theme switches that the prior length-only key
        // missed.
        if (
            chart._lastLutStops &&
            chart._lastLutSeriesPalette === seriesPalette &&
            chart._lastLutLabelCount === labelCount
        ) {
            lutStops = chart._lastLutStops;
        } else {
            const palette = resolvePalette(
                seriesPalette,
                theme.gradientStops,
                labelCount,
            );
            lutStops = paletteToStops(palette);
            chart._lastLutStops = lutStops;
            chart._lastLutSeriesPalette = seriesPalette;
            chart._lastLutLabelCount = labelCount;
        }
    } else {
        chart._lastLutStops = null;
        chart._lastLutSeriesPalette = null;
        chart._lastLutLabelCount = -1;
    }

    chart._gradientCache = ensureGradientTexture(
        glManager,
        chart._gradientCache,
        lutStops,
    );

    if (useGrid) {
        renderFacetedFrame(chart, glManager, domain, theme, {
            xIsDate,
            yIsDate,
            cssWidth,
            cssHeight,
        });
    } else {
        // Single-plot path (no splits, or `"overlay"` mode).
        chart._facetGrid = null;
        renderSinglePlotFrame(chart, glManager, domain, theme, {
            xIsDate,
            yIsDate,
            cssWidth,
            cssHeight,
            hasColorCol,
        });
    }

    // Defer the chrome (axes/legend/tooltip) draw past the GPU fence so
    // the chrome canvas doesn't present ahead of the GL glyphs on resize.
    // `renderCartesianChromeOverlay` reads the `_last*` frame state set
    // above, which stays stable until the next `_fullRender`.
    chart._defer2D(() => renderCartesianChromeOverlay(chart));
}

interface RenderFrameCtx {
    xIsDate: boolean;
    yIsDate: boolean;
    cssWidth: number;
    cssHeight: number;
}

interface SinglePlotCtx extends RenderFrameCtx {
    hasColorCol: boolean;
}

function buildXDomain(
    chart: CartesianChart,
    min: number,
    max: number,
    isDate: boolean,
): AxisDomain {
    return {
        min,
        max,
        label:
            chart._xLabel || (chart._xIsRowIndex ? "Row" : chart._xName || ""),
        isDate,
        dateModifiers: isDate
            ? chart.getDateModifiers(chart._xName)
            : undefined,
    };
}

function buildYDomain(
    chart: CartesianChart,
    min: number,
    max: number,
    isDate: boolean,
): AxisDomain {
    return {
        min,
        max,
        label: chart._yLabel || chart._yName,
        isDate,
        dateModifiers: isDate
            ? chart.getDateModifiers(chart._yName)
            : undefined,
    };
}

/**
 * Wrap a value-axis dictionary into the single-level `CategoricalDomain`
 * the categorical axis painter expects. Caches by reference identity on
 * the chart so chrome-overlay redraws on hover don't rebuild the domain.
 */
function buildCategoricalDomainFromDict(
    dictionary: string[],
    label: string,
): CategoricalDomain {
    let maxLabelChars = 0;
    for (const s of dictionary) {
        if (s.length > maxLabelChars) {
            maxLabelChars = s.length;
        }
    }

    const level: CategoricalLevel = {
        labels: dictionary.slice(),
        runs: [],
        maxLabelChars,
    };
    return {
        levels: [level],
        numRows: dictionary.length,
        levelLabels: [label],
    };
}

/**
 * Dispatch each axis side to the categorical painter when its source
 * column is post-aggregation `string`-typed, or to the numeric painter
 * otherwise. Used by both single-plot and faceted (per-cell) chrome
 * overlays.
 */
function renderCartesianCellAxes(
    chart: CartesianChart,
    canvas: Canvas2D,
    layout: PlotLayout,
    xDomain: AxisDomain,
    yDomain: AxisDomain,
    xTicks: number[],
    yTicks: number[],
    theme: Theme,
    dpr: number,
): void {
    if (chart._xIsString && chart._xCategoryDomain) {
        const ctx = getScaledContext(canvas, dpr);
        if (ctx) {
            renderCategoricalXTicks(ctx, layout, chart._xCategoryDomain, theme);
        }
    } else {
        renderCellXAxis(
            canvas,
            xDomain,
            layout,
            xTicks,
            theme,
            true,
            dpr,
            chart.getColumnFormatter(chart._xName, "tick"),
        );
    }

    if (chart._yIsString && chart._yCategoryDomain) {
        const ctx = getScaledContext(canvas, dpr);
        if (ctx) {
            renderCategoricalYTicks(ctx, layout, chart._yCategoryDomain, theme);
        }
    } else {
        renderCellYAxis(
            canvas,
            yDomain,
            layout,
            yTicks,
            theme,
            true,
            dpr,
            chart.getColumnFormatter(chart._yName, "tick"),
        );
    }
}

/**
 * Original single-plot render path — all series drawn into one
 * `PlotLayout` with one projection matrix. Used when splits are absent
 * or when `facet_mode === "overlay"`.
 */
function renderSinglePlotFrame(
    chart: CartesianChart,
    glManager: WebGLContextManager,
    domain: { xMin: number; xMax: number; yMin: number; yMax: number },
    theme: Theme,
    ctx: SinglePlotCtx,
): void {
    const gl = glManager.gl;
    const { cssWidth, cssHeight, xIsDate, yIsDate, hasColorCol } = ctx;

    // Materialize per-axis categorical domains from the build-pass
    // dictionaries before measuring gutters — the leaf-rotation budget
    // in `measureCategoricalAxisHeight` depends on `maxLabelChars`.
    chart._xCategoryDomain =
        chart._xIsString && chart._xCategoryDictionary.length > 0
            ? buildCategoricalDomainFromDict(
                  chart._xCategoryDictionary,
                  chart._xLabel || chart._xName || "",
              )
            : null;
    chart._yCategoryDomain =
        chart._yIsString && chart._yCategoryDictionary.length > 0
            ? buildCategoricalDomainFromDict(
                  chart._yCategoryDictionary,
                  chart._yLabel || chart._yName || "",
              )
            : null;

    // One-pass plot-width / plot-height estimate to size the
    // categorical gutter overrides; same approach as series-render.
    const estRight = legendRightGutter(
        chart._pluginConfig,
        hasColorCol,
        80,
        legendEntryCount(chart),
    );
    const estLeftPlain = 55 + (chart._yLabel ? 16 : 0);
    const estPlotWidth = Math.max(1, cssWidth - estLeftPlain - estRight);
    const leftExtra = chart._yCategoryDomain
        ? measureCategoricalAxisWidth(chart._yCategoryDomain)
        : undefined;
    const bottomExtra = chart._xCategoryDomain
        ? measureCategoricalAxisHeight(chart._xCategoryDomain, estPlotWidth)
        : undefined;

    const isMap = chart._renderMode === "map";
    const bareMap = isMap && !chart._pluginConfig.numeric_axes;
    const layout = new PlotLayout(
        cssWidth,
        cssHeight,
        bareMap
            ? {
                  hasXLabel: false,
                  hasYLabel: false,
                  hasLegend: hasColorCol,
                  leftExtra: 0,
                  bottomExtra: 0,
                  rightExtra:
                      hasColorCol &&
                      resolveLegendMode(
                          chart._pluginConfig,
                          legendEntryCount(chart),
                      ) === "sidebar"
                          ? legendSidebarWidth(chart._pluginConfig, 80)
                          : 0,
              }
            : {
                  hasXLabel: !!chart._xLabel,
                  hasYLabel: !!chart._yLabel,
                  hasLegend: hasColorCol,
                  leftExtra,
                  bottomExtra,
                  rightExtra: estRight,
              },
    );
    chart._lastLayout = layout;
    if (chart._zoomController) {
        chart._zoomController.updateLayout(layout);
    }

    const projection = layout.buildProjectionMatrix(
        domain.xMin,
        domain.xMax,
        domain.yMin,
        domain.yMax,
        undefined,
        undefined,
        undefined,
        rebaseOrigin(chart._xOrigin),
        rebaseOrigin(chart._yOrigin),
    );

    const xDomain = buildXDomain(chart, domain.xMin, domain.xMax, xIsDate);
    const yDomain = buildYDomain(chart, domain.yMin, domain.yMax, yIsDate);
    const numericTicks = computeTicks(xDomain, yDomain, layout);
    const xTicks = chart._xIsString ? [] : numericTicks.xTicks;
    const yTicks = chart._yIsString ? [] : numericTicks.yTicks;

    // Defer the gridline draw past the GPU fence (see `_defer2D`) so the
    // gridline canvas doesn't present ahead of the GL glyphs on resize.
    // The closure captures this frame's `layout` / ticks / `theme`.
    const dpr = glManager.dpr;
    const gridlineCanvas = chart._gridlineCanvas;
    if (gridlineCanvas && !isMap) {
        chart._defer2D(() => {
            // One-shot destructive prep (resizes + clears + scales to
            // DPR). `renderGridlines` itself is non-destructive.
            initCanvas(gridlineCanvas, layout, dpr);
            renderGridlines(
                gridlineCanvas,
                layout,
                xTicks,
                yTicks,
                theme,
                dpr,
                xIsDate,
                yIsDate,
            );
        });
    } else if (gridlineCanvas && isMap) {
        // Map mode draws no cartesian gridlines, but the gridline
        // canvas may carry stale ink from a prior cartesian chart
        // type. Reset it to a clean transparent surface so the
        // basemap (rendered into the GL canvas below) reads as the
        // only background layer.
        chart._defer2D(() => initCanvas(gridlineCanvas, layout, dpr));
    }

    renderInPlotFrame(gl, layout, glManager.dpr, () => {
        if (isMap) {
            chart.renderBackground(
                glManager,
                layout,
                projection,
                domain,
                rebaseOrigin(chart._xOrigin),
                rebaseOrigin(chart._yOrigin),
            );
        }

        chart.glyph.draw(chart, glManager, projection);
    });

    chart._lastXDomain = xDomain;
    chart._lastYDomain = yDomain;
    chart._lastXTicks = xTicks;
    chart._lastYTicks = yTicks;
    chart._lastGradientStops = theme.gradientStops;
    chart._lastHasColorCol = hasColorCol;
}

/**
 * Faceted render path — one sub-plot per split, laid out in a grid.
 * Each facet gets its own `PlotLayout` (with canvas-absolute margins),
 * its own projection matrix, and one `drawSeries(s)` dispatch inside
 * its scissor rect. Shader, buffers, gradient texture, and zoom
 * controller state are all shared.
 *
 * Shared-zoom mode uses one global domain for every facet's projection
 * (current default). Independent-zoom mode (Stage 6) will consult a
 * per-facet `ZoomController`.
 */
function renderFacetedFrame(
    chart: CartesianChart,
    glManager: WebGLContextManager,
    domain: { xMin: number; xMax: number; yMin: number; yMax: number },
    theme: Theme,
    ctx: RenderFrameCtx,
): void {
    const gl = glManager.gl;
    const { cssWidth, cssHeight, xIsDate, yIsDate } = ctx;

    // Materialize per-axis categorical domains (shared across facets:
    // the build dictionary is global, so slot N refers to the same
    // string in every cell). Faceted layout still uses the default
    // per-cell gutters from `buildFacetGrid` — rotated leaf labels in
    // tight cells may overflow but won't crash.
    chart._xCategoryDomain =
        chart._xIsString && chart._xCategoryDictionary.length > 0
            ? buildCategoricalDomainFromDict(
                  chart._xCategoryDictionary,
                  chart._xLabel || chart._xName || "",
              )
            : null;
    chart._yCategoryDomain =
        chart._yIsString && chart._yCategoryDictionary.length > 0
            ? buildCategoricalDomainFromDict(
                  chart._yCategoryDictionary,
                  chart._yLabel || chart._yName || "",
              )
            : null;

    const labels = chart._splitGroups.map((g) => g.prefix);

    // Legend: reserve space only when the user wired a color column.
    //   - string column: categorical swatches from `_uniqueColorLabels`.
    //   - numeric column: gradient bar from `_colorMin/_colorMax`.
    //   - no color column: no legend (facets alone don't warrant one).
    const hasCategoricalLegend =
        chart._colorIsString && chart._uniqueColorLabels.size > 1;
    const hasGradientLegend =
        !!chart._colorName &&
        !chart._colorIsString &&
        chart._colorMin < chart._colorMax;
    const hasLegend = hasCategoricalLegend || hasGradientLegend;

    // Use the frame-local effective flags (set in
    // `renderCartesianFrame`) so independent-zoom mode falls through
    // to per-cell axes without mutating the user's stored
    // `_facetConfig.shared_x_axis` / `shared_y_axis`. Continuous
    // charts always have both axes, so the false branch maps to
    // per-cell mode (never to "none", which is reserved for tree
    // charts).
    const isMap = chart._renderMode === "map";
    const bareMap = isMap && !chart._pluginConfig.numeric_axes;
    const grid: FacetGrid = buildFacetGrid(labels, {
        cssWidth,
        cssHeight,
        xAxis: bareMap
            ? "none"
            : chart._lastEffectiveSharedX
              ? "outer"
              : "cell",
        yAxis: bareMap
            ? "none"
            : chart._lastEffectiveSharedY
              ? "outer"
              : "cell",
        hasLegend:
            hasLegend &&
            resolveLegendMode(chart._pluginConfig, legendEntryCount(chart)) ===
                "sidebar",
        legendWidth: legendSidebarWidth(chart._pluginConfig, 96),
        hasXLabel: !bareMap && !!chart._xLabel,
        hasYLabel: !bareMap && !!chart._yLabel,
        gap: chart._facetConfig.facet_padding,
    });
    chart._facetGrid = grid;

    // Grid invariant: every cell has the same plot rect dimensions.
    // Downstream code (tick sampling, projection math) depends on
    // this. The O(N) comparison runs at most once per frame and bails
    // at the first mismatch — cheap enough to leave on unconditionally.
    if (grid.cells.length > 1) {
        const r0 = grid.cells[0].layout.plotRect;
        for (let i = 1; i < grid.cells.length; i++) {
            const r = grid.cells[i].layout.plotRect;
            if (r.width !== r0.width || r.height !== r0.height) {
                console.warn(
                    `facet-grid: cell ${i} size (${r.width}×${r.height}) ` +
                        `differs from cell 0 (${r0.width}×${r0.height})`,
                );
                break;
            }
        }
    }

    // `_lastLayout` backs the hover hit-test in `continuous-interact.ts`.
    // In faceted mode the hover routine resolves the facet under the
    // cursor and consults that cell's layout directly; for legacy
    // fallback (shouldn't fire), publish the first cell's layout.
    chart._lastLayout = grid.cells[0]?.layout ?? null;

    // Keep every controller's layout pointer fresh for wheel/pan math.
    chart.syncFacetZoomLayouts(grid.cells);
    const independent = chart._facetConfig.zoom_mode === "independent";

    // Cells are resolved one by one when either the zoom or an axis
    // extent is per-facet. Each cell then gets a BASE domain — its own
    // extent on an independent axis, the chart-wide one elsewhere — and
    // `facetVisibleDomain` applies the owning controller's zoom to it:
    // the shared controller zooms every base by the same proportion, a
    // per-facet controller zooms only its own. Otherwise every cell
    // draws the single `domain` resolved by `renderCartesianFrame`.
    const axes = chart.facetAxisIndependence();
    const perCell = independent || axes.x || axes.y;
    const sharedBase: FacetDomain = {
        xMin: chart._xMin,
        xMax: chart._xMax,
        yMin: chart._yMin,
        yMax: chart._yMax,
    };

    chart._facetBaseDomains.length = 0;
    if (perCell) {
        const fx = chart._facetXRanges;
        const fy = chart._facetYRanges;
        for (let i = 0; i < grid.cells.length; i++) {
            const own = i < fx.count && i < fy.count;
            chart._facetBaseDomains[i] = resolveFacetBase(
                axes.x && own,
                axes.y && own,
                fx.min[i],
                fx.max[i],
                fy.min[i],
                fy.max[i],
                sharedBase,
            );
        }
    }

    const xDomain = buildXDomain(chart, domain.xMin, domain.xMax, xIsDate);
    const yDomain = buildYDomain(chart, domain.yMin, domain.yMax, yIsDate);

    // Gridlines + per-facet axes use the first cell's layout for tick
    // sampling (all cells have identical plotRect dimensions). Per-facet
    // rendering then reuses the same tick arrays. Categorical sides
    // skip numeric tick computation; the categorical painter handles
    // its own label placement off the dictionary.
    const sampleLayout = grid.cells[0]?.layout;
    const numericFacetTicks = sampleLayout
        ? computeTicks(xDomain, yDomain, sampleLayout)
        : { xTicks: [], yTicks: [] };
    const xTicks = chart._xIsString ? [] : numericFacetTicks.xTicks;
    const yTicks = chart._yIsString ? [] : numericFacetTicks.yTicks;

    // One-shot destructive prep for the gridline + WebGL canvases.
    // Both phases below are per-facet; calling their destructive
    // helpers (initCanvas / renderInPlotFrame) in the loop would wipe
    // every previously-drawn facet, leaving only the last cell visible.
    //
    // The gridline draws are deferred past the GPU fence (see
    // `_defer2D`) so the gridline canvas doesn't present ahead of the GL
    // glyphs on resize. `initCanvas` is deferred first so it runs before
    // the per-facet `renderGridlines` closures below (FIFO flush order);
    // the GL prep (`clearAndSetupFrame`) and draws stay in this pass.
    const dpr = glManager.dpr;
    const gridlineCanvas = chart._gridlineCanvas;
    if (gridlineCanvas && sampleLayout) {
        chart._defer2D(() => initCanvas(gridlineCanvas, sampleLayout, dpr));
    }

    clearAndSetupFrame(gl);

    for (let i = 0; i < grid.cells.length; i++) {
        const cell = grid.cells[i];
        const facetDomain = perCell
            ? chart.facetVisibleDomain(i, sharedBase, cell.layout.plotRect)
            : domain;

        // `buildProjectionMatrix` must run before `renderGridlines`:
        // it seeds the padded-domain fields on `cell.layout` that
        // `dataToPixel` (used by gridline tick → pixel mapping) reads.
        // Skipping this order leaves the layout on its default
        // `[0, 1]` padded domain, and every tick pixel falls outside
        // the cell's `plotRect`, so `drawGridlinesX/Y` filters them
        // all out and the gridline canvas stays blank.
        const projection = cell.layout.buildProjectionMatrix(
            facetDomain.xMin,
            facetDomain.xMax,
            facetDomain.yMin,
            facetDomain.yMax,
            undefined,
            undefined,
            undefined,
            rebaseOrigin(chart._xOrigin),
            rebaseOrigin(chart._yOrigin),
        );

        // Per-facet ticks: reuse the shared arrays when every cell draws
        // the same domain, compute fresh ones per cell otherwise. The
        // result is stamped on `cell.frame` so the chrome overlay and
        // the axis hover indicators — which repaint without re-running
        // this pass — read back exactly what the cell was drawn with.
        // Categorical sides carry no numeric ticks, as in the shared
        // path.
        let cellXTicks = xTicks;
        let cellYTicks = yTicks;
        if (perCell) {
            const cellTicks = computeTicks(
                buildXDomain(
                    chart,
                    facetDomain.xMin,
                    facetDomain.xMax,
                    xIsDate,
                ),
                buildYDomain(
                    chart,
                    facetDomain.yMin,
                    facetDomain.yMax,
                    yIsDate,
                ),
                cell.layout,
            );
            cellXTicks = chart._xIsString ? [] : cellTicks.xTicks;
            cellYTicks = chart._yIsString ? [] : cellTicks.yTicks;
            cell.frame = {
                xMin: facetDomain.xMin,
                xMax: facetDomain.xMax,
                yMin: facetDomain.yMin,
                yMax: facetDomain.yMax,
                xTicks: cellXTicks,
                yTicks: cellYTicks,
            };
        }

        // Map mode skips gridlines entirely; the basemap layer is
        // rendered into the GL canvas inside the facet's scissor below.
        if (gridlineCanvas && !isMap) {
            // Deferred to the post-fence 2D flush. The closure captures
            // this facet's `cell` (whose `cell.layout` already carries
            // the padded domain from `buildProjectionMatrix` above) plus
            // the frame-local ticks, so it stays correct without
            // recomputing at flush time.
            chart._defer2D(() => {
                renderGridlines(
                    gridlineCanvas,
                    cell.layout,
                    cellXTicks,
                    cellYTicks,
                    theme,
                    dpr,
                    xIsDate,
                    yIsDate,
                );
            });
        }

        withScissor(gl, cell.layout, glManager.dpr, () => {
            if (isMap) {
                chart.renderBackground(
                    glManager,
                    cell.layout,
                    projection,
                    facetDomain,
                    rebaseOrigin(chart._xOrigin),
                    rebaseOrigin(chart._yOrigin),
                );
            }

            chart.glyph.drawSeries(chart, glManager, projection, i);
        });
    }

    chart._lastXDomain = xDomain;
    chart._lastYDomain = yDomain;
    chart._lastXTicks = xTicks;
    chart._lastYTicks = yTicks;
    chart._lastGradientStops = theme.gradientStops;
    chart._lastHasColorCol = hasLegend;
}

/**
 * Redraw the chrome canvas only. Used for lightweight hover updates.
 */
export function renderCartesianChromeOverlay(chart: CartesianChart): void {
    paintCartesianChromeOverlay(chart);
    chart.presentOverlay();
}

function paintCartesianChromeOverlay(chart: CartesianChart): void {
    if (
        !chart._chromeCanvas ||
        !chart._lastLayout ||
        !chart._lastXDomain ||
        !chart._lastYDomain ||
        !chart._glManager
    ) {
        return;
    }

    // One-shot destructive prep for the chrome canvas — resizes to
    // CSS × DPR and scales the transform. Per-facet calls below read
    // the already-prepared context via `getScaledContext` so the
    // bitmap persists across the loop.
    initCanvas(chart._chromeCanvas, chart._lastLayout, chart._glManager.dpr);
    if (chart._facetGrid) {
        renderFacetedChromeOverlay(chart);
    } else {
        renderSinglePlotChromeOverlay(chart);
    }
}

function renderSinglePlotChromeOverlay(chart: CartesianChart): void {
    const layout = chart._lastLayout!;
    const theme = chart._resolveTheme();
    const dpr = chart._glManager?.dpr ?? 1;
    const isMap = chart._renderMode === "map";

    if (isMap) {
        if (chart._pluginConfig.numeric_axes) {
            const mt = computeMapDegreeTicks(layout);
            renderCellXAxis(
                chart._chromeCanvas!,
                chart._lastXDomain!,
                layout,
                mt.xTicks,
                theme,
                !!chart._xLabel,
                dpr,
                mt.formatX,
            );
            renderCellYAxis(
                chart._chromeCanvas!,
                chart._lastYDomain!,
                layout,
                mt.yTicks,
                theme,
                !!chart._yLabel,
                dpr,
                mt.formatY,
            );
        }

        chart.renderMapChrome(chart._chromeCanvas!, layout, theme, dpr);
    } else {
        renderCartesianCellAxes(
            chart,
            chart._chromeCanvas!,
            layout,
            chart._lastXDomain!,
            chart._lastYDomain!,
            chart._lastXTicks!,
            chart._lastYTicks!,
            theme,
            dpr,
        );
    }

    const legendMode = resolveLegendMode(
        chart._pluginConfig,
        legendEntryCount(chart),
    );
    let legendPainted = false;
    if (chart._lastHasColorCol && legendMode !== "none") {
        const stops = chart._lastGradientStops ?? theme.gradientStops;
        const floating = legendMode === "floating";
        const view: LegendPaintView = {
            mode: floating ? "floating" : "sidebar",
            legend: chart._legend,
            title: chart._colorName ?? undefined,
            opacity: chart._pluginConfig.legend_opacity,
        };
        const floatBox = floating
            ? chart._legend.floatingBox(
                  chart._pluginConfig,
                  layout.cssWidth,
                  layout.cssHeight,
                  legendFit(chart, theme),
              )
            : null;
        if (chart._colorIsString && chart._uniqueColorLabels.size > 0) {
            const palette = resolvePalette(
                theme.seriesPalette,
                stops,
                chart._uniqueColorLabels.size,
            );
            if (floatBox) {
                renderCategoricalLegendAt(
                    chart._chromeCanvas!,
                    floatBox,
                    chart._uniqueColorLabels,
                    palette,
                    theme,
                    view,
                );
            } else {
                renderCategoricalLegend(
                    chart._chromeCanvas!,
                    layout,
                    chart._uniqueColorLabels,
                    palette,
                    theme,
                    view,
                );
            }

            legendPainted = true;
        } else if (chart._colorName) {
            const colorDomain = {
                min: chart._colorMin,
                max: chart._colorMax,
                label: chart._colorName,
            };
            const formatter = chart.getColumnFormatter(
                chart._colorName,
                "value",
            );
            if (floatBox) {
                renderLegendAt(
                    chart._chromeCanvas!,
                    floatBox,
                    colorDomain,
                    stops,
                    theme,
                    formatter,
                    view,
                );
            } else {
                renderLegend(
                    chart._chromeCanvas!,
                    layout,
                    colorDomain,
                    stops,
                    theme,
                    formatter,
                    view,
                );
            }

            legendPainted = true;
        }
    }

    if (!legendPainted) {
        chart._legend.clearPainted();
    }

    renderScatterLabels(chart, chart._chromeCanvas!, layout, 0, 1);

    if (chart._hoveredIndex >= 0 && chart._xData && chart._yData) {
        renderTooltip(chart, chart._chromeCanvas!, layout);
    }
}

function renderFacetedChromeOverlay(chart: CartesianChart): void {
    const grid = chart._facetGrid!;
    const canvas = chart._chromeCanvas!;
    const theme = chart._resolveTheme();
    const dpr = chart._glManager?.dpr ?? 1;
    const sharedXTicks = chart._lastXTicks!;
    const sharedYTicks = chart._lastYTicks!;
    const xDomain = chart._lastXDomain!;
    const yDomain = chart._lastYDomain!;
    const isMap = chart._renderMode === "map";

    // Read the frame-local effective flags set by `renderCartesianFrame`
    // — these already fold in the independent-zoom and independent-axis
    // overrides (an outer axis has no single domain to show once cells
    // differ), so `sharedX` / `sharedY` true here implies every cell
    // draws the same domain on that side.
    //
    // Categorical axes additionally force per-cell rendering: the
    // outer-axis painter is numeric-only and the shared dictionary
    // already produces the same labels in every cell, so a per-cell
    // categorical axis is equivalent to a shared one visually.
    const sharedX = chart._lastEffectiveSharedX && !chart._xIsString;
    const sharedY = chart._lastEffectiveSharedY && !chart._yIsString;

    // Shared X axis: one outer band across the bottom of the grid,
    // with ticks painted per-column (one pass per bottom-row cell).
    // Shared Y axis: one outer band down the left, ticks per-row
    // (one pass per leftmost-column cell). Map mode replaces both
    // with `renderMapChrome` (attribution + scale bar), painted once
    // over the whole facet grid.
    const mapAxes = isMap && chart._pluginConfig.numeric_axes;
    const sharedMapTicks =
        mapAxes && grid.cells.length > 0
            ? computeMapDegreeTicks(grid.cells[0].layout)
            : null;
    if (isMap) {
        chart.renderMapChrome(canvas, chart._lastLayout!, theme, dpr);
    }

    if ((!isMap || sharedMapTicks) && sharedX && grid.outerXAxisRect) {
        renderOuterXAxis(
            canvas,
            grid.outerXAxisRect,
            xDomain,
            sharedMapTicks ? sharedMapTicks.xTicks : sharedXTicks,
            bottomRowLayouts(grid),
            theme,
            !!chart._xLabel,
            dpr,
            sharedMapTicks
                ? sharedMapTicks.formatX
                : chart.getColumnFormatter(chart._xName, "tick"),
        );
    }

    if ((!isMap || sharedMapTicks) && sharedY && grid.outerYAxisRect) {
        renderOuterYAxis(
            canvas,
            grid.outerYAxisRect,
            yDomain,
            sharedMapTicks ? sharedMapTicks.yTicks : sharedYTicks,
            leftColumnLayouts(grid),
            theme,
            !!chart._yLabel,
            dpr,
            sharedMapTicks
                ? sharedMapTicks.formatY
                : chart.getColumnFormatter(chart._yName, "tick"),
        );
    }

    // Per-facet axes for the non-shared sides + title strips.
    // Map mode skips per-cell axis rendering (no cartesian axes
    // belong on a map) but still paints facet titles and labels.
    for (let i = 0; i < grid.cells.length; i++) {
        const cell = grid.cells[i];

        // `cell.frame` is what the last full frame drew this cell with
        // when it resolved cells one by one (independent zoom or an
        // independent axis extent); without it every cell shares the
        // chart's single domain and ticks.
        const f = cell.frame;
        const localX = f ? { ...xDomain, min: f.xMin, max: f.xMax } : xDomain;
        const localY = f ? { ...yDomain, min: f.yMin, max: f.yMax } : yDomain;
        const cellMapTicks = mapAxes
            ? computeMapDegreeTicks(cell.layout)
            : null;
        const ticks = cellMapTicks
            ? cellMapTicks
            : {
                  xTicks: f?.xTicks ?? sharedXTicks,
                  yTicks: f?.yTicks ?? sharedYTicks,
              };

        if ((!isMap || cellMapTicks) && !sharedX) {
            if (chart._xIsString && chart._xCategoryDomain) {
                const cellCtx = getScaledContext(canvas, dpr);
                if (cellCtx) {
                    renderCategoricalXTicks(
                        cellCtx,
                        cell.layout,
                        chart._xCategoryDomain,
                        theme,
                    );
                }
            } else {
                renderCellXAxis(
                    canvas,
                    localX,
                    cell.layout,
                    ticks.xTicks,
                    theme,
                    !!chart._xLabel,
                    dpr,
                    cellMapTicks
                        ? cellMapTicks.formatX
                        : chart.getColumnFormatter(chart._xName, "tick"),
                );
            }
        }

        if ((!isMap || cellMapTicks) && !sharedY) {
            if (chart._yIsString && chart._yCategoryDomain) {
                const cellCtx = getScaledContext(canvas, dpr);
                if (cellCtx) {
                    renderCategoricalYTicks(
                        cellCtx,
                        cell.layout,
                        chart._yCategoryDomain,
                        theme,
                    );
                }
            } else {
                renderCellYAxis(
                    canvas,
                    localY,
                    cell.layout,
                    ticks.yTicks,
                    theme,
                    !!chart._yLabel,
                    dpr,
                    cellMapTicks
                        ? cellMapTicks.formatY
                        : chart.getColumnFormatter(chart._yName, "tick"),
                );
            }
        }

        if (cell.titleRect) {
            drawFacetTitle(canvas, cell.label, cell.titleRect, theme, dpr);
        }

        renderScatterLabels(chart, canvas, cell.layout, i, i + 1);
    }

    // Shared legend: categorical (string color) or gradient
    const legendMode = resolveLegendMode(
        chart._pluginConfig,
        legendEntryCount(chart),
    );
    const floating = legendMode === "floating";
    const legendAnchor = floating
        ? chart._legend.floatingBox(
              chart._pluginConfig,
              chart._lastLayout!.cssWidth,
              chart._lastLayout!.cssHeight,
              legendFit(chart, theme),
          )
        : grid.legendRect;
    let legendPainted = false;
    if (chart._lastHasColorCol && legendMode !== "none" && legendAnchor) {
        const stops = chart._lastGradientStops ?? theme.gradientStops;
        const view: LegendPaintView = {
            mode: floating ? "floating" : "sidebar",
            legend: chart._legend,
            title: chart._colorName ?? undefined,
            sidebarGutter: floating ? undefined : grid.legendRect?.width,
            opacity: chart._pluginConfig.legend_opacity,
        };
        if (chart._colorIsString && chart._uniqueColorLabels.size > 0) {
            const palette = resolvePalette(
                theme.seriesPalette,
                stops,
                Math.max(1, chart._uniqueColorLabels.size),
            );
            renderCategoricalLegendAt(
                canvas,
                legendAnchor,
                chart._uniqueColorLabels,
                palette,
                theme,
                view,
            );
            legendPainted = true;
        } else if (chart._colorName) {
            // Numeric gradient legend in the shared outer rect. The
            // label sits above the bar, so inset the rect's top by
            // the usual 20 px that `renderLegend` reserves.
            renderLegendAt(
                canvas,
                floating
                    ? legendAnchor
                    : {
                          x: legendAnchor.x,
                          y: legendAnchor.y + 20,
                          width: legendAnchor.width,
                          height: legendAnchor.height - 20,
                      },
                {
                    min: chart._colorMin,
                    max: chart._colorMax,
                    label: chart._colorName,
                },
                stops,
                theme,
                chart.getColumnFormatter(chart._colorName, "value"),
                view,
            );
            legendPainted = true;
        }
    }

    if (!legendPainted) {
        chart._legend.clearPainted();
    }

    // Coordinated hover / click indicators across facets. The tooltip
    // lines are whatever the last resolved lazy fetch produced (or
    // null while a fetch is still in flight); `renderCanvasTooltip`
    // paints crosshair + ring regardless, but skips the text box
    // until lines are available. See `handleCartesianHover`.
    if (chart._hoveredIndex >= 0 && chart._xData && chart._yData) {
        // `_xData`/`_yData` are rebased; `dataToPixel` expects absolute
        // domain coords (matching `paddedXMin`/`paddedXMax`), so undo
        // the rebase before mapping.
        const xOrigin = isNaN(chart._xOrigin) ? 0 : chart._xOrigin;
        const yOrigin = isNaN(chart._yOrigin) ? 0 : chart._yOrigin;
        const dataX = chart._xData[chart._hoveredIndex] + xOrigin;
        const dataY = chart._yData[chart._hoveredIndex] + yOrigin;
        const sourceFacet = seriesFromIndex(chart, chart._hoveredIndex);
        const opts = chart.glyph.tooltipOptions();
        const axisInd = axisIndicatorsEnabled(chart, opts);
        const style = tooltipStyleOf(chart._pluginConfig);
        const tooltipGrid = chart._lazyTooltip.grid ?? [];

        for (let i = 0; i < grid.cells.length; i++) {
            const cell = grid.cells[i];
            const isSource = i === sourceFacet;

            // Pixel position inside this facet for the source point's
            // data coordinate — ghost indicator in non-source facets.
            const pos = cell.layout.dataToPixel(dataX, dataY);
            const plot = cell.layout.plotRect;
            if (
                pos.px < plot.x ||
                pos.px > plot.x + plot.width ||
                pos.py < plot.y ||
                pos.py > plot.y + plot.height
            ) {
                continue;
            }

            if (isSource && axisInd) {
                renderAxisHoverIndicators(
                    canvas,
                    cell.layout,
                    theme,
                    dpr,
                    cartesianAxisIndicators(
                        chart,
                        cell.layout,
                        pos,
                        dataX,
                        dataY,
                        cell.frame,
                    ),
                    style.opacity,
                );
            }

            const coordinated = chart._facetConfig.coordinated_tooltip;
            const content = isSource || coordinated ? tooltipGrid : [];
            renderCanvasTooltip(canvas, pos, content, cell.layout, theme, dpr, {
                ...style,
                crosshair: opts.crosshair && (!isSource || !axisInd),
                highlightRadius: isSource ? opts.highlightRadius : 0,
            });
        }
    }
}

/**
 * Map a flat slotted index back to its series (facet) index.
 */
export function seriesFromIndex(
    chart: CartesianChart,
    flatIdx: number,
): number {
    if (chart._seriesCapacity <= 0) {
        return 0;
    }

    return Math.floor(flatIdx / chart._seriesCapacity);
}

/**
 * Maximum scatter labels painted in a single chrome pass. Beyond this
 * we sample with a fixed stride so the canvas pass stays bounded as
 * the user zooms out. The chrome overlay redraws on hover, so an
 * unbounded `fillText` loop would stutter on every mouse move.
 */
const MAX_SCATTER_LABELS = 5_000;

/**
 * Draw the scatter-label column (slot 4) as 2D text next to each
 * visible point. Labels are anchored slightly to the right of the
 * point and vertically centered on it, painted in the theme's
 * `labelColor`. Caller scopes us to a series range so faceted mode
 * draws only the cell's own labels.
 */
function renderScatterLabels(
    chart: CartesianChart,
    canvas: Canvas2D,
    layout: PlotLayout,
    seriesStart: number,
    seriesEnd: number,
): void {
    if (!chart._labels || !chart._xData || !chart._yData) {
        return;
    }

    const dict = chart._labels.dictionary;
    const labelData = chart._labels.data;
    const xData = chart._xData;
    const yData = chart._yData;
    const xOrigin = isNaN(chart._xOrigin) ? 0 : chart._xOrigin;
    const yOrigin = isNaN(chart._yOrigin) ? 0 : chart._yOrigin;
    const cap = chart._seriesCapacity;
    if (cap <= 0) {
        return;
    }

    let visibleCount = 0;
    for (let s = seriesStart; s < seriesEnd; s++) {
        visibleCount += chart._seriesUploadedCounts[s] ?? 0;
    }

    if (visibleCount === 0) {
        return;
    }

    const dpr = chart._glManager?.dpr ?? 1;
    const ctx = getScaledContext(canvas, dpr);
    if (!ctx) {
        return;
    }

    const theme = chart._resolveTheme();
    const plot = layout.plotRect;
    const stride = Math.max(1, Math.ceil(visibleCount / MAX_SCATTER_LABELS));

    ctx.save();
    ctx.font = theme.fonts.tick.css;
    ctx.fillStyle = theme.labelColor;
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";

    for (let s = seriesStart; s < seriesEnd; s++) {
        const count = chart._seriesUploadedCounts[s] ?? 0;
        const base = s * cap;
        for (let j = 0; j < count; j += stride) {
            const idx = base + j;
            const dictIdx = labelData[idx];
            if (dictIdx < 0) {
                continue;
            }

            const { px, py } = layout.dataToPixel(
                xData[idx] + xOrigin,
                yData[idx] + yOrigin,
            );
            if (
                px < plot.x ||
                px > plot.x + plot.width ||
                py < plot.y ||
                py > plot.y + plot.height
            ) {
                continue;
            }

            ctx.fillText(dict[dictIdx], px + 8, py - 4);
        }
    }

    ctx.restore();
}

function renderTooltip(
    chart: CartesianChart,
    canvas: Canvas2D,
    layout: PlotLayout,
): void {
    const idx = chart._hoveredIndex;
    if (idx < 0 || !chart._xData || !chart._yData) {
        return;
    }

    const xOrigin = isNaN(chart._xOrigin) ? 0 : chart._xOrigin;
    const yOrigin = isNaN(chart._yOrigin) ? 0 : chart._yOrigin;
    const dataX = chart._xData[idx] + xOrigin;
    const dataY = chart._yData[idx] + yOrigin;
    const pos = layout.dataToPixel(dataX, dataY);

    // Lines come from the async lazy tooltip fetch kicked off in
    // `handleCartesianHover`. While a fetch is in flight this is
    // `null`; the canvas tooltip helper still paints the crosshair /
    // highlight ring but skips the text box.
    const grid = chart._lazyTooltip.grid ?? [];
    const theme = chart._resolveTheme();
    const dpr = chart._glManager?.dpr ?? 1;
    const opts = chart.glyph.tooltipOptions();
    const axisInd = axisIndicatorsEnabled(chart, opts);
    if (axisInd) {
        renderAxisHoverIndicators(
            canvas,
            layout,
            theme,
            dpr,
            cartesianAxisIndicators(chart, layout, pos, dataX, dataY),
            chart._pluginConfig.tooltip_opacity,
        );
    }

    renderCanvasTooltip(canvas, pos, grid, layout, theme, dpr, {
        ...tooltipStyleOf(chart._pluginConfig),
        crosshair: opts.crosshair && !axisInd,
        highlightRadius: opts.highlightRadius,
    });
}

function axisIndicatorsEnabled(
    chart: CartesianChart,
    opts: { axisIndicators: boolean },
): boolean {
    return (
        opts.axisIndicators &&
        (chart._renderMode !== "map" || !!chart._pluginConfig.numeric_axes)
    );
}

function cartesianAxisIndicators(
    chart: CartesianChart,
    layout: PlotLayout,
    pos: { px: number; py: number },
    dataX: number,
    dataY: number,
    frame?: FacetFrame,
): AxisIndicator[] {
    let xText: string;
    let yText: string;
    const xOverride = chart.getColumnFormatter(chart._xName, "tick");
    const yOverride = chart.getColumnFormatter(chart._yName, "tick");
    if (chart._renderMode === "map") {
        const mt = computeMapDegreeTicks(layout);
        const [lon, lat] = mercatorToLonLat(dataX, dataY);
        xText = xOverride ? xOverride(lon) : mt.formatX(dataX);
        yText = yOverride ? yOverride(lat) : mt.formatY(dataY);
    } else {
        // The label's precision follows the tick step of the axis the
        // hovered point sits on — the facet cell's own ticks when the
        // frame resolved its axes per cell, the shared ones otherwise.
        const xFmt =
            xOverride ??
            stepTickFormatter(
                chart._lastXDomain?.isDate,
                frame?.xTicks ?? chart._lastXTicks,
                chart._lastXDomain?.dateModifiers,
            );
        const yFmt =
            yOverride ??
            stepTickFormatter(
                chart._lastYDomain?.isDate,
                frame?.yTicks ?? chart._lastYTicks,
                chart._lastYDomain?.dateModifiers,
            );
        xText = xFmt(dataX);
        yText = yFmt(dataY);
    }

    return [
        { side: "bottom", px: pos.px, py: pos.py, text: xText },
        { side: "left", px: pos.px, py: pos.py, text: yText },
    ];
}
