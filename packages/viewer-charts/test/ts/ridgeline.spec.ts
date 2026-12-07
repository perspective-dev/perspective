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
import type { ViewerConfigUpdate } from "@perspective-dev/viewer";
import { expect, test } from "@perspective-dev/test";
import {
    calibratePlotBaseline,
    gotoBasic,
    repinTooltips,
    restoreChart,
    sweepPinnedTooltipHits,
    tooltipValue,
    waitOneFrame,
} from "./helpers";

async function loadTwoRidges(
    page: Page,
    config: Record<string, unknown>,
): Promise<void> {
    await page.evaluate(async (config) => {
        const worker = (window as any).__TEST_WORKER__;
        await worker.table(
            {
                x: ["a", "b", "c", "a", "b", "c"],
                ridge: ["back", "back", "back", "front", "front", "front"],
                v: [10, 10, 10, 10, 10, 10],
            },
            { name: "ridges" },
        );

        const viewer = document.querySelector("perspective-viewer") as any;
        await viewer.restore({
            table: "ridges",
            plugin: "Ridgeline",
            columns: ["v"],
            group_by: ["x"],
            split_by: ["ridge"],
            ...config,
        });

        await viewer.flush();
    }, config);

    await waitOneFrame(page);
    await waitOneFrame(page);
}

async function splitAt(page: Page, fx: number, fy: number) {
    const box = await page.evaluate(() => {
        const host = document.querySelector(
            'perspective-viewer > [slot]:not([slot^="tab-"])',
        )!;

        const r = host.getBoundingClientRect();
        return { x: r.x, y: r.y, w: r.width, h: r.height };
    });

    const [cells] = await repinTooltips(
        page,
        [{ x: box.x + box.w * fx, y: box.y + box.h * fy }],
        1000,
    );

    return cells ? tooltipValue(cells, "Split") : undefined;
}

async function captureClicks(page: Page): Promise<void> {
    await page.evaluate(() => {
        const clicks: unknown[] = [];
        (window as any).__ridgeClicks = clicks;
        document
            .querySelector("perspective-viewer")!
            .addEventListener("perspective-click", (event) => {
                clicks.push((event as CustomEvent).detail);
            });
    });
}

test.describe("Ridgeline", () => {
    test.beforeEach(async ({ page }) => {
        await gotoBasic(page);
    });

    test("the lower ridge wins where two ridges overlap", async ({ page }) => {
        await loadTwoRidges(page, { plugin_config: { ridge_overlap: 4 } });
        for (const fy of [0.35, 0.5, 0.65]) {
            expect(await splitAt(page, 0.5, fy)).toBe("front");
        }

        expect(await splitAt(page, 0.5, 0.08)).toBe("back");
    });

    test("clicking a ridge from last_group_by_grid filters by its row and ridge value", async ({
        page,
    }) => {
        await restoreChart(page, {
            plugin: "Ridgeline",
            columns: ["Sales"],
            group_by: ["Category", "Region"],
            plugin_config: { facet_mode: "last_group_by_grid" },
        } as ViewerConfigUpdate);

        await captureClicks(page);
        const hits = await sweepPinnedTooltipHits(page, { minDistinct: 1 });
        expect(hits.length).toBeGreaterThan(0);

        await expect
            .poll(() =>
                page.evaluate(() => (window as any).__ridgeClicks.length),
            )
            .toBeGreaterThan(0);

        const clicks = await page.evaluate(
            () => (window as any).__ridgeClicks as any[],
        );
        const detail = clicks[clicks.length - 1];
        const filter = detail.config.filter as unknown[][];
        expect(filter.map((x) => x[0])).toEqual(["Category", "Region"]);
        expect(filter[1][2]).toEqual(tooltipValue(hits[0].cells, "Region"));
        expect(typeof detail.row).toBe("object");
    });

    test("without split_by it draws the same plot as Y Area", async ({
        page,
    }) => {
        const view = {
            columns: ["Sales"],
            group_by: ["Category"],
        };

        await restoreChart(page, {
            plugin: "Y Area",
            ...view,
        } as ViewerConfigUpdate);
        await waitOneFrame(page);
        const reference = await calibratePlotBaseline(page);

        await restoreChart(page, {
            plugin: "Ridgeline",
            ...view,
        } as ViewerConfigUpdate);
        await waitOneFrame(page);
        expect(await calibratePlotBaseline(page)).toEqual(reference);
    });
});
