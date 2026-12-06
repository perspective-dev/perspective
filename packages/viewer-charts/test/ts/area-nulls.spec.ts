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
import {
    calibratePlotBaseline,
    gotoBasic,
    repinTooltips,
    waitOneFrame,
} from "./helpers";

async function loadNulls(
    page: Page,
    config: Record<string, unknown>,
): Promise<void> {
    await page.evaluate(async (config) => {
        const worker = (window as any).__TEST_WORKER__;
        if (!(window as any).__areaNulls) {
            (window as any).__areaNulls = true;
            await worker.table(
                {
                    x: ["a", "b", "c", "d", "e"],
                    v: [5, 0, null, 7, 8],
                },
                { name: "area_nulls" },
            );
        }

        const viewer = document.querySelector("perspective-viewer") as any;
        await viewer.restore({
            table: "area_nulls",
            plugin: "Y Area",
            columns: ["v"],
            group_by: ["x"],
            ...config,
        });

        await viewer.flush();
    }, config);

    await waitOneFrame(page);
    await waitOneFrame(page);
}

async function tooltipCategories(page: Page): Promise<string[]> {
    const box = await page.evaluate(() => {
        const host = document.querySelector(
            'perspective-viewer > [slot]:not([slot^="tab-"])',
        )!;

        const r = host.getBoundingClientRect();
        return { x: r.x, y: r.y, w: r.width, h: r.height };
    });

    const points = [];
    for (let fx = 0.1; fx <= 0.95; fx += 0.03) {
        points.push({ x: box.x + box.w * fx, y: box.y + box.h * 0.85 });
    }

    const tooltips = await repinTooltips(page, points);
    return tooltips.map((cells) => cells[0]);
}

test.describe("Area nulls", () => {
    test.beforeEach(async ({ page }) => {
        await gotoBasic(page);
    });

    test("a null leaves a gap with no tooltip by default", async ({ page }) => {
        await loadNulls(page, {});
        const categories = await tooltipCategories(page);
        expect(categories).toContain("d");
        expect(categories).not.toContain("c");
    });

    test("interpolate zero draws the null at 0", async ({ page }) => {
        await loadNulls(page, {
            columns: ["w"],
            expressions: { w: 'coalesce("v", 0)' },
        });
        const reference = await calibratePlotBaseline(page);

        await loadNulls(page, {
            columns_config: { v: { interpolate: "zero" } },
        });
        expect(await calibratePlotBaseline(page)).toEqual(reference);
    });

    for (const plugin of ["Y Area", "Y Line"]) {
        test(`${plugin}: interpolate solid draws more than skip`, async ({
            page,
        }) => {
            await loadNulls(page, { plugin });
            const gapped = await calibratePlotBaseline(page);

            await loadNulls(page, {
                plugin,
                columns_config: { v: { interpolate: "solid" } },
            });
            expect(await calibratePlotBaseline(page)).toBeGreaterThan(gapped);
        });
    }

    test("a bridged null shows no tooltip", async ({ page }) => {
        await loadNulls(page, {
            columns_config: { v: { interpolate: "solid" } },
        });
        const categories = await tooltipCategories(page);
        expect(categories).toContain("d");
        expect(categories).not.toContain("c");
    });
});
