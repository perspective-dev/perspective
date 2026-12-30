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

import { test, expect } from "@playwright/test";

const PAGE = "/rust/perspective-ui/tests/html/index.html";

async function shown(page: any) {
    return await page.evaluate(() => {
        const viewport = document.getElementById("viewport")!;
        const inputs = Array.from(viewport.querySelectorAll("input"));
        return {
            first: inputs[0]?.id,
            count: inputs.length,
            height: viewport.scrollHeight,
        };
    });
}

async function scroll(page: any, top: number) {
    await page.evaluate(async (top: number) => {
        const viewport = document.getElementById("viewport")!;
        const scrolled = new Promise((x) =>
            viewport.addEventListener("scroll", x, { once: true }),
        );

        viewport.scrollTop = top;
        await scrolled;
    }, top);
}

test.beforeEach(async ({ page }) => {
    await page.goto(PAGE);
    await page.waitForFunction(() => "fixtures" in window);
    await page.evaluate(() => {
        const fixtures = (window as any).fixtures;
        (window as any).fixture = new fixtures.ScrollFixture(document.body);
    });
});

test.describe("F18 a list which draws the rows in view", () => {
    test("draws the rows in view and keeps the full height", async ({
        page,
    }) => {
        expect(await shown(page)).toEqual({
            first: "row0",
            count: 4,
            height: 25000,
        });

        await scroll(page, 5000);
        expect(await shown(page)).toEqual({
            first: "row200",
            count: 4,
            height: 25000,
        });
    });

    test("a row which stays in view keeps its element and focus", async ({
        page,
    }) => {
        await page.locator("#row2").fill("kept");
        await scroll(page, 30);
        await expect(page.locator("#row2")).toBeFocused();
        await expect(page.locator("#row2")).toHaveValue("kept");
        expect((await shown(page)).first).toBe("row1");
    });

    test("follows a change to its items", async ({ page }) => {
        await page.evaluate(() => (window as any).fixture.resize(2));
        expect(await shown(page)).toEqual({
            first: "row0",
            count: 2,
            height: 100,
        });
    });
});
