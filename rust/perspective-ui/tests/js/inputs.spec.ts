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

async function caret(page: any, at: number) {
    await page.locator("#rejects").evaluate((x: any, at: number) => {
        x.focus();
        x.setSelectionRange(at, at);
    }, at);
}

test.beforeEach(async ({ page }) => {
    await page.goto(PAGE);
    await page.waitForFunction(() => "fixtures" in window);
    await page.evaluate(() => {
        const fixtures = (window as any).fixtures;
        (window as any).fixture = new fixtures.InputsFixture(document.body);
    });
});

test.describe("F17 inputs bound to a store", () => {
    test("a handler which rejects text puts the value back", async ({
        page,
    }) => {
        await caret(page, 3);
        await page.locator("#rejects").pressSequentially("d1e");
        await expect(page.locator("#rejects")).toHaveValue("abcde");
        expect(await page.evaluate(() => (window as any).fixture.text())).toBe(
            "abcde",
        );
    });

    test("typing in the middle keeps the caret", async ({ page }) => {
        await caret(page, 1);
        await page.locator("#rejects").pressSequentially("xy");
        await expect(page.locator("#rejects")).toHaveValue("axybc");
    });

    test("a binding which runs replaces what the user typed", async ({
        page,
    }) => {
        await page.locator("#silent").fill("zzz");
        await page.evaluate(() => (window as any).fixture.set_text("ABC"));
        await expect(page.locator("#silent")).toHaveValue("abc");
    });

    test("a binding which runs replaces what the user checked", async ({
        page,
    }) => {
        await page.locator("#check").check();
        await page.evaluate(() => (window as any).fixture.set_count(1));
        await expect(page.locator("#check")).not.toBeChecked();
        await page.evaluate(() => (window as any).fixture.set_count(11));
        await expect(page.locator("#check")).toBeChecked();
    });
});
