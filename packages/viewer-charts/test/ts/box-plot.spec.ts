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
import { gotoBasic, restoreChart, sweepPinnedTooltips } from "./helpers";

const EXPRESSIONS = {
    "Sales 1": '"Sales"',
    "Sales 2": '"Sales"',
    "Sales 3": '"Sales"',
    "Sales 4": '"Sales"',
};

const AGGREGATES = {
    Sales: "median",
    "Sales 1": "q1",
    "Sales 2": "q3",
    "Sales 3": "min",
    "Sales 4": "max",
};

async function captureClicks(page: Page): Promise<void> {
    await page.evaluate(() => {
        const clicks: unknown[] = [];
        (window as any).__boxClicks = clicks;
        document
            .querySelector("perspective-viewer")!
            .addEventListener("perspective-click", (event) => {
                clicks.push((event as CustomEvent).detail);
            });
    });
}

test.describe("Box", () => {
    test.beforeEach(async ({ page }) => {
        await gotoBasic(page);
    });

    test("the tooltip lists only the filled slots", async ({ page }) => {
        await restoreChart(page, {
            plugin: "Box",
            columns: ["Sales", "Sales 1", "Sales 2"],
            expressions: EXPRESSIONS,
            aggregates: AGGREGATES,
            group_by: ["Category"],
        } as ViewerConfigUpdate);

        const tooltips = await sweepPinnedTooltips(page, { minDistinct: 1 });
        expect(tooltips.length).toBeGreaterThan(0);
        for (const cells of tooltips) {
            expect(cells).toEqual(
                expect.arrayContaining(["Q3", "Median", "Q1"]),
            );
            expect(cells).not.toContain("Low");
            expect(cells).not.toContain("High");
        }
    });

    test("clicking a box filters by its group and split with the median column", async ({
        page,
    }) => {
        await restoreChart(page, {
            plugin: "Box",
            columns: ["Sales", "Sales 1", "Sales 2", "Sales 3", "Sales 4"],
            expressions: EXPRESSIONS,
            aggregates: AGGREGATES,
            group_by: ["Category"],
            split_by: ["Region"],
        } as ViewerConfigUpdate);

        await captureClicks(page);
        const tooltips = await sweepPinnedTooltips(page, { minDistinct: 1 });
        expect(tooltips.length).toBeGreaterThan(0);

        await expect
            .poll(() => page.evaluate(() => (window as any).__boxClicks.length))
            .toBeGreaterThan(0);

        const clicks = await page.evaluate(
            () => (window as any).__boxClicks as any[],
        );
        const detail = clicks[clicks.length - 1];
        const columns = detail.config.filter.map((x: unknown[]) => x[0]);
        expect(detail.column_names).toEqual(["Sales"]);
        expect(columns).toEqual(["Category", "Region"]);
    });

    test("switching to Box aggregates the column it places by median", async ({
        page,
    }) => {
        await restoreChart(page, {
            plugin: "Y Bar",
            columns: ["Sales"],
            group_by: ["Category"],
        } as ViewerConfigUpdate);

        await restoreChart(page, { plugin: "Box" } as ViewerConfigUpdate);
        const config = await page.evaluate(() =>
            (document.querySelector("perspective-viewer") as any).save(),
        );

        expect(config.columns[0]).toEqual("Sales");
        expect(config.aggregates).toEqual({ Sales: "median" });
    });
});
