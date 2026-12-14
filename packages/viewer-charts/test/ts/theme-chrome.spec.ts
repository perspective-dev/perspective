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

import type { Page } from "@playwright/test";
import { expect, test } from "@perspective-dev/test";
import { gotoBasic, restoreChart, waitOneFrame } from "./helpers";

const FRAME_RGB: [number, number, number] = [255, 0, 255];
const ZERO_RGB: [number, number, number] = [0, 255, 255];

async function setPluginStyle(
    page: Page,
    name: string,
    value: string,
): Promise<void> {
    await page.evaluate(
        async ([name, value]) => {
            const viewer = document.querySelector("perspective-viewer")!;
            const plugin = [...viewer.children].find((x) =>
                x.shadowRoot?.querySelector('[part="gridlines"]'),
            ) as HTMLElement;

            plugin.style.setProperty(name, value);
            await viewer.restyleElement();
        },
        [name, value],
    );
    await waitOneFrame(page);
}

async function countPixels(
    page: Page,
    part: string,
    rgb: [number, number, number],
): Promise<number> {
    return await page.evaluate(
        ([part, r, g, b]) => {
            const viewer = document.querySelector("perspective-viewer")!;
            const canvas = [...viewer.children]
                .map((x) =>
                    x.shadowRoot?.querySelector<HTMLCanvasElement>(
                        `[part="${part}"]`,
                    ),
                )
                .find((x) => !!x)!;

            const sampler = document.createElement("canvas");
            sampler.width = canvas.width;
            sampler.height = canvas.height;
            const ctx = sampler.getContext("2d")!;
            ctx.drawImage(canvas, 0, 0);
            const data = ctx.getImageData(
                0,
                0,
                sampler.width,
                sampler.height,
            ).data;

            let count = 0;
            for (let i = 0; i < data.length; i += 4) {
                if (
                    data[i] === r &&
                    data[i + 1] === g &&
                    data[i + 2] === b &&
                    data[i + 3] === 255
                ) {
                    count++;
                }
            }

            return count;
        },
        [part, ...rgb] as [string, number, number, number],
    );
}

async function markColumns(
    page: Page,
    rgb: [number, number, number],
): Promise<number[]> {
    return await page.evaluate(([r, g, b]) => {
        const viewer = document.querySelector("perspective-viewer")!;
        const canvas = [...viewer.children]
            .map((x) =>
                x.shadowRoot?.querySelector<HTMLCanvasElement>(
                    '[part="glyphs"]',
                ),
            )
            .find((x) => !!x)!;

        const sampler = document.createElement("canvas");
        sampler.width = canvas.width;
        sampler.height = canvas.height;
        const ctx = sampler.getContext("2d")!;
        ctx.drawImage(canvas, 0, 0);
        const data = ctx.getImageData(0, 0, sampler.width, sampler.height).data;

        const columns = new Set<number>();
        for (let i = 0; i < data.length; i += 4) {
            if (
                data[i] === r &&
                data[i + 1] === g &&
                data[i + 2] === b &&
                data[i + 3] === 255
            ) {
                columns.add((i / 4) % sampler.width);
            }
        }

        return [...columns].sort((a, b) => a - b);
    }, rgb);
}

async function sampleArea(
    page: Page,
): Promise<{ fill: number; opaque: number }> {
    return await page.evaluate(() => {
        const viewer = document.querySelector("perspective-viewer")!;
        const canvas = [...viewer.children]
            .map((x) =>
                x.shadowRoot?.querySelector<HTMLCanvasElement>(
                    '[part="glyphs"]',
                ),
            )
            .find((x) => !!x)!;

        const sampler = document.createElement("canvas");
        sampler.width = canvas.width;
        sampler.height = canvas.height;
        const ctx = sampler.getContext("2d")!;
        ctx.drawImage(canvas, 0, 0);
        const data = ctx.getImageData(0, 0, sampler.width, sampler.height).data;

        const alphas = new Map<number, number>();
        let opaque = 0;
        for (let i = 3; i < data.length; i += 4) {
            if (data[i] === 255) {
                opaque++;
            } else if (data[i] > 0) {
                alphas.set(data[i], (alphas.get(data[i]) ?? 0) + 1);
            }
        }

        const fill = [...alphas.entries()].sort((a, b) => b[1] - a[1])[0];

        return { fill: fill?.[0] ?? 0, opaque };
    });
}

test.describe("chart theme chrome", () => {
    test.beforeEach(async ({ page }) => {
        await gotoBasic(page);
        await restoreChart(page, {
            plugin: "X/Y Scatter",
            columns: ["Quantity", "Profit"],
        });
    });

    test("canvas layers are exposed as parts", async ({ page }) => {
        const parts = await page.evaluate(() => {
            const viewer = document.querySelector("perspective-viewer")!;
            const plugin = [...viewer.children].find((x) =>
                x.shadowRoot?.querySelector("canvas"),
            )!;

            return [...plugin.shadowRoot!.querySelectorAll("canvas")].map((x) =>
                x.getAttribute("part"),
            );
        });

        expect(parts).toEqual(["gridlines", "glyphs", "chrome"]);
    });

    test("plot frame is drawn only when the theme colors it", async ({
        page,
    }) => {
        expect(await countPixels(page, "glyphs", FRAME_RGB)).toBe(0);
        await setPluginStyle(
            page,
            "--psp-charts--plot-frame--color",
            `rgb(${FRAME_RGB.join(", ")})`,
        );

        await expect
            .poll(() => countPixels(page, "glyphs", FRAME_RGB))
            .toBeGreaterThan(0);
    });

    test("zero line is drawn where zero is inside the domain", async ({
        page,
    }) => {
        await setPluginStyle(
            page,
            "--psp-charts--zero-line--color",
            `rgb(${FRAME_RGB.join(", ")})`,
        );

        await expect
            .poll(() => countPixels(page, "glyphs", FRAME_RGB))
            .toBeGreaterThan(0);
    });

    test("a ridge chart draws no zero line on a ridge baseline", async ({
        page,
    }) => {
        await restoreChart(page, {
            plugin: "Y Area",
            plugin_config: { facet_mode: "ridge" },
            columns: ["Sales"],
            group_by: ["Category"],
            split_by: ["Region"],
        });

        await setPluginStyle(
            page,
            "--psp-charts--zero-line--color",
            `rgb(${ZERO_RGB.join(", ")})`,
        );

        await setPluginStyle(
            page,
            "--psp-charts--plot-frame--color",
            `rgb(${FRAME_RGB.join(", ")})`,
        );

        await expect
            .poll(() => countPixels(page, "glyphs", FRAME_RGB))
            .toBeGreaterThan(0);

        expect(await countPixels(page, "glyphs", ZERO_RGB)).toBe(0);
    });

    test("registration marks follow the category axis when zooming", async ({
        page,
    }) => {
        await restoreChart(page, {
            plugin: "Y Bar",
            group_by: ["State"],
            columns: ["Sales"],
        });

        await setPluginStyle(page, "--psp-charts--gridline--marks", "cross");
        await setPluginStyle(
            page,
            "--psp-charts--gridline--color",
            `rgb(${FRAME_RGB.join(", ")})`,
        );

        await expect
            .poll(async () => (await markColumns(page, FRAME_RGB)).length)
            .toBeGreaterThan(0);

        const before = await markColumns(page, FRAME_RGB);
        await page.mouse.move(500, 300);
        for (let i = 0; i < 6; i++) {
            await page.mouse.wheel(0, -40);
        }

        await expect
            .poll(() => markColumns(page, FRAME_RGB))
            .not.toEqual(before);
    });

    test("an area fill composites at its opacity under an opaque edge line", async ({
        page,
    }) => {
        await restoreChart(page, {
            plugin: "Y Area",
            group_by: ["State"],
            columns: ["Sales"],
        });

        await setPluginStyle(page, "--psp-charts--area--opacity", "0.5");
        await expect
            .poll(async () => (await sampleArea(page)).fill)
            .toBeGreaterThan(125);

        const { fill, opaque } = await sampleArea(page);
        expect(fill).toBeLessThan(131);
        expect(opaque).toBeGreaterThan(0);
    });

    test("plugin_config area_opacity overrides the theme opacity", async ({
        page,
    }) => {
        await restoreChart(page, {
            plugin: "Y Area",
            group_by: ["State"],
            columns: ["Sales"],
            plugin_config: { area_opacity: 0.5 },
        });

        await setPluginStyle(page, "--psp-charts--area--opacity", "0.2");
        await expect
            .poll(async () => (await sampleArea(page)).fill)
            .toBeGreaterThan(125);

        expect((await sampleArea(page)).fill).toBeLessThan(131);
    });
});
