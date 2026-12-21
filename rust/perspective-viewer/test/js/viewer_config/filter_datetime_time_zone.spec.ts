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

import { test, expect } from "../helpers.ts";
import type { Page } from "@playwright/test";

test.use({ timezoneId: "America/New_York" });

test.beforeEach(async ({ page }) => {
    await page.goto("/rust/perspective-viewer/test/html/superstore-debug.html");
    await page.evaluate(async () => {
        while (!(window as any)["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });
});

async function restore(page: Page, config: object) {
    await page.evaluate(async (config) => {
        const viewer = document.querySelector("perspective-viewer")!;
        await viewer.restore({ settings: true, ...config });
    }, config);
}

async function savedFilter(page: Page) {
    return await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")!;
        await viewer.flush();
        return (await viewer.save()).filter;
    });
}

test.describe("Datetime filter time zone", () => {
    test("a summer instant shows and parses in the browser's offset at that instant", async ({
        page,
    }) => {
        await restore(page, {
            plugin: "Debug Styled",
            columns: ["Order Date"],
            filter: [["Order Date", ">", 1719806400000]],
        });

        const input = page.locator("perspective-viewer input.datetime-filter");
        await expect(input).toHaveValue("2024-07-01T00:00:00.000");
        await input.fill("2024-07-02T00:00");
        expect(await savedFilter(page)).toEqual([
            ["Order Date", ">", 1719892800000],
        ]);
    });

    test("a column's date_format timeZone sets the filter's time zone", async ({
        page,
    }) => {
        await restore(page, {
            plugin: "Debug Styled",
            columns: ["Order Date"],
            columns_config: {
                "Order Date": { date_format: { timeZone: "Asia/Tokyo" } },
            },
            filter: [["Order Date", ">", 1719806400000]],
        });

        const input = page.locator("perspective-viewer input.datetime-filter");
        await expect(input).toHaveValue("2024-07-01T13:00:00.000");
        await input.fill("2024-07-01T09:00");
        expect(await savedFilter(page)).toEqual([
            ["Order Date", ">", 1719792000000],
        ]);
    });
});
