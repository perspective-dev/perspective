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

import { expect, test } from "@perspective-dev/test";
import {
    calibratePlotBaseline,
    gotoBasic,
    restoreChart,
    waitOneFrame,
    type PlotRegionFrac,
} from "./helpers";
import { MAP_CONFIG } from "./map-helpers";

type Page = import("@playwright/test").Page;

const ALL_MODES = ["shared", "independent_x", "independent_y", "independent"];

/** Every chart type that lays `split_by` out as a grid of cells. */
const GRID_CHARTS = [
    { plugin: "X/Y Scatter", columns: ["Sales", "Profit"] },
    { plugin: "X/Y Line", columns: ["Sales", "Profit"] },
    { plugin: "Y Bar", columns: ["Sales"] },
    { plugin: "X Bar", columns: ["Sales"] },
    { plugin: "Y Line", columns: ["Sales"] },
    { plugin: "Y Area", columns: ["Sales"] },
    { plugin: "Y Scatter", columns: ["Sales"] },
    {
        plugin: "Candlestick",
        columns: ["Sales", "Profit", "Quantity", "Discount"],
    },
    { plugin: "OHLC", columns: ["Sales", "Profit", "Quantity", "Discount"] },
    { plugin: "Box", columns: ["Sales", "Profit", "Quantity"] },
];

/**
 * Grid-mode views whose splits differ widely in magnitude, each with
 * the modes that must visibly change the rendering. A mode is listed
 * only where it is guaranteed to: on a band chart whose every split
 * covers every category, freeing the category side alone changes
 * nothing, so only the value side and `"independent"` are asserted.
 */
const EFFECT_CASES = [
    {
        name: "X/Y Scatter",
        config: {
            plugin: "X/Y Scatter",
            columns: ["Sales", "Profit"],
            split_by: ["Category"],
        },
        base: {},
        modes: ["independent_x", "independent_y", "independent"],
    },
    {
        name: "Y Bar",
        config: {
            plugin: "Y Bar",
            columns: ["Sales"],
            group_by: ["Region"],
            split_by: ["Category"],
        },
        base: { facet_mode: "grid" },
        modes: ["independent_y", "independent"],
    },
    {
        name: "X Bar",
        config: {
            plugin: "X Bar",
            columns: ["Sales"],
            group_by: ["Region"],
            split_by: ["Category"],
        },
        base: { facet_mode: "grid" },
        modes: ["independent_x", "independent"],
    },
    {
        name: "Y Line on a date axis",
        config: {
            plugin: "Y Line",
            columns: ["Profit"],
            group_by: ["Order Date"],
            split_by: ["Category"],
        },
        base: { facet_mode: "grid" },
        modes: ["independent_y", "independent"],
    },
    {
        name: "Candlestick",
        config: {
            plugin: "Candlestick",
            columns: ["Sales", "Profit", "Quantity", "Discount"],
            group_by: ["Category"],
            split_by: ["Region"],
        },
        base: { facet_mode: "grid" },
        modes: ["independent_y", "independent"],
    },
];

/**
 * The right-hand third of the canvas. With three or more splits in a
 * landscape viewport the grid has at least two columns, so this strip
 * never overlaps the first (top-left) cell.
 */
const RIGHT_STRIP: PlotRegionFrac = { x: 0.64, y: 0.05, w: 0.34, h: 0.9 };

async function schemaField(page: Page, key: string) {
    return await page.evaluate(async (key) => {
        const viewer = document.querySelector("perspective-viewer")!;
        const plugin = await (viewer as any).getPlugin();
        const schema = plugin.plugin_config_schema?.({}) ?? { fields: [] };
        const flat: any[] = [];
        const walk = (fields: any[]) => {
            for (const f of fields) {
                if (f.kind === "Group") {
                    walk(f.fields);
                } else {
                    flat.push(f);
                }
            }
        };

        walk(schema.fields);
        return flat.find((f) => f.key === key) ?? null;
    }, key);
}

async function savedPluginConfig(page: Page) {
    return await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")!;
        return ((await (viewer as any).save()) as any).plugin_config ?? {};
    });
}

async function restoreError(page: Page, config: Record<string, unknown>) {
    return await page.evaluate(async (config) => {
        const viewer = document.querySelector("perspective-viewer")!;
        try {
            await (viewer as any).restore(config);
            return null;
        } catch (e: any) {
            return e.message ?? String(e);
        }
    }, config);
}

async function settle(page: Page) {
    await waitOneFrame(page);
    await waitOneFrame(page);
}

/**
 * Restore `plugin_config` and let the chart redraw. Every call passes
 * the whole intended config, so the result does not depend on whether
 * the host merges or replaces it.
 */
async function setPluginConfig(
    page: Page,
    plugin_config: Record<string, unknown>,
) {
    await restoreChart(page, { plugin_config } as never);
    await settle(page);
}

/** Wheel at a point given as fractions of the chart element's box. */
async function wheelAt(page: Page, fx: number, fy: number, deltaY: number) {
    const box = await page.evaluate(() => {
        const host = document.querySelector(
            'perspective-viewer > [slot]:not([slot^="tab-"])',
        )!;

        const r = host.getBoundingClientRect();
        return { x: r.x, y: r.y, w: r.width, h: r.height };
    });

    await page.mouse.move(box.x + box.w * fx, box.y + box.h * fy);
    await page.mouse.wheel(0, deltaY);
    await settle(page);
}

test.describe("facet_axis_mode", () => {
    test.beforeEach(async ({ page }) => {
        await gotoBasic(page);
    });

    test.describe("schema", () => {
        for (const config of GRID_CHARTS) {
            test(`${config.plugin} offers all four modes, default shared`, async ({
                page,
            }) => {
                await restoreChart(page, {
                    ...config,
                    group_by: ["Category"],
                    split_by: ["Region"],
                } as never);
                await settle(page);

                const field = await schemaField(page, "facet_axis_mode");
                expect(field).not.toBeNull();
                expect(field.default).toEqual("shared");
                expect(field.variants.map((v: any) => v.value)).toEqual(
                    ALL_MODES,
                );
            });
        }

        test("maps offer only shared and independent", async ({ page }) => {
            await restoreChart(page, {
                ...MAP_CONFIG,
                split_by: ["Category"],
            } as never);
            await settle(page);

            const field = await schemaField(page, "facet_axis_mode");
            expect(field).not.toBeNull();
            expect(field.default).toEqual("shared");
            expect(field.variants.map((v: any) => v.value)).toEqual([
                "shared",
                "independent",
            ]);

            // The aspect lock ties both axes together, so a one-axis
            // mode is not a valid value on a map.
            const error = await restoreError(page, {
                plugin_config: { facet_axis_mode: "independent_x" },
            });

            expect(error).toContain("Invalid `plugin_config.facet_axis_mode`");
        });

        test("Treemap, Sunburst and Heatmap do not advertise it", async ({
            page,
        }) => {
            for (const plugin of ["Treemap", "Sunburst", "Heatmap"]) {
                await restoreChart(page, {
                    plugin,
                    columns: ["Sales"],
                    group_by: ["Region"],
                    split_by: ["Category"],
                } as never);
                await settle(page);
                expect(await schemaField(page, "facet_axis_mode")).toBeNull();
            }
        });

        test("it is hidden while a ridge mode is active", async ({ page }) => {
            await restoreChart(page, {
                plugin: "Y Line",
                columns: ["Sales"],
                group_by: ["Category"],
                split_by: ["Region"],
            } as never);
            await settle(page);
            expect(await schemaField(page, "facet_axis_mode")).not.toBeNull();

            await setPluginConfig(page, { facet_mode: "ridge" });
            expect(await schemaField(page, "facet_axis_mode")).toBeNull();
        });

        test("a non-default value round-trips save() and the default is stripped", async ({
            page,
        }) => {
            await restoreChart(page, {
                plugin: "X/Y Scatter",
                columns: ["Sales", "Profit"],
                split_by: ["Category"],
                plugin_config: { facet_axis_mode: "independent_y" },
            } as never);
            await settle(page);
            expect(await savedPluginConfig(page)).toEqual({
                facet_axis_mode: "independent_y",
            });

            await setPluginConfig(page, { facet_axis_mode: "shared" });
            expect(await savedPluginConfig(page)).toEqual({});
        });
    });

    test.describe("effect", () => {
        for (const { name, config, base, modes } of EFFECT_CASES) {
            test(`${name}: independent modes rescale the cells, shared restores them`, async ({
                page,
            }) => {
                await restoreChart(page, {
                    ...config,
                    plugin_config: base,
                } as never);
                await settle(page);
                const sharedPixels = await calibratePlotBaseline(page);
                expect(sharedPixels).toBeGreaterThan(0);

                for (const facet_axis_mode of modes) {
                    await setPluginConfig(page, { ...base, facet_axis_mode });
                    const pixels = await calibratePlotBaseline(page);
                    expect(pixels).toBeGreaterThan(0);
                    expect(pixels).not.toEqual(sharedPixels);
                }

                // The explicit default draws exactly what omitting the
                // key draws.
                await setPluginConfig(page, {
                    ...base,
                    facet_axis_mode: "shared",
                });
                expect(await calibratePlotBaseline(page)).toEqual(
                    sharedPixels,
                );
            });
        }

        test("no effect when the splits overlay in one plot", async ({
            page,
        }) => {
            // The series family defaults to `facet_mode: "overlay"`.
            await restoreChart(page, {
                plugin: "Y Bar",
                columns: ["Sales"],
                group_by: ["Region"],
                split_by: ["Category"],
            } as never);
            await settle(page);
            const overlayPixels = await calibratePlotBaseline(page);

            await setPluginConfig(page, { facet_axis_mode: "independent" });
            expect(await calibratePlotBaseline(page)).toEqual(overlayPixels);
        });

        test("no effect without split_by", async ({ page }) => {
            await restoreChart(page, {
                plugin: "X/Y Scatter",
                columns: ["Sales", "Profit"],
            } as never);
            await settle(page);
            const singlePixels = await calibratePlotBaseline(page);

            await setPluginConfig(page, { facet_axis_mode: "independent" });
            expect(await calibratePlotBaseline(page)).toEqual(singlePixels);
        });

        test("a facet with a single value still renders", async ({ page }) => {
            // "lone" holds one point: no extent of its own on either
            // axis, so it takes the shared one instead of collapsing.
            await page.evaluate(async () => {
                const worker = (window as any).__TEST_WORKER__;
                await worker.table(
                    {
                        x: [1, 2, 3, 4, 100, 200, 300, 50],
                        y: [10, 20, 30, 40, 1000, 2000, 3000, 500],
                        group: [
                            "small",
                            "small",
                            "small",
                            "small",
                            "large",
                            "large",
                            "large",
                            "lone",
                        ],
                    },
                    { name: "facet_axes" },
                );

                const viewer = document.querySelector(
                    "perspective-viewer",
                ) as any;

                await viewer.restore({
                    table: "facet_axes",
                    plugin: "X/Y Scatter",
                    columns: ["x", "y"],
                    split_by: ["group"],
                    plugin_config: { facet_axis_mode: "independent" },
                });

                await viewer.flush();
            });

            await settle(page);
            expect(await savedPluginConfig(page)).toEqual({
                facet_axis_mode: "independent",
            });
            expect(await calibratePlotBaseline(page)).toBeGreaterThan(0);
        });
    });

    test.describe("zoom", () => {
        const SCATTER = {
            plugin: "X/Y Scatter",
            columns: ["Sales", "Profit"],
            split_by: ["Category"],
        };

        test("shared facet zoom moves every cell", async ({ page }) => {
            await restoreChart(page, {
                ...SCATTER,
                plugin_config: { facet_axis_mode: "independent" },
            } as never);
            await settle(page);
            const before = await calibratePlotBaseline(page, {
                plotRegionFrac: RIGHT_STRIP,
            });

            // Wheel inside the first cell; the cells in the right-hand
            // strip follow by the same share of their own range.
            await wheelAt(page, 0.12, 0.25, -500);
            const after = await calibratePlotBaseline(page, {
                plotRegionFrac: RIGHT_STRIP,
            });

            expect(after).not.toEqual(before);
        });

        test("independent facet zoom moves only the cell under the cursor", async ({
            page,
        }) => {
            await restoreChart(page, {
                ...SCATTER,
                plugin_config: {
                    facet_axis_mode: "independent",
                    facet_zoom_mode: "independent",
                },
            } as never);
            await settle(page);
            const whole = await calibratePlotBaseline(page);
            const right = await calibratePlotBaseline(page, {
                plotRegionFrac: RIGHT_STRIP,
            });

            await wheelAt(page, 0.12, 0.25, -500);
            expect(await calibratePlotBaseline(page)).not.toEqual(whole);
            expect(
                await calibratePlotBaseline(page, {
                    plotRegionFrac: RIGHT_STRIP,
                }),
            ).toEqual(right);
        });
    });
});
