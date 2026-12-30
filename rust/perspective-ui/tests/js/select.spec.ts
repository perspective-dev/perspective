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

async function values(page: any) {
    return await page.evaluate(() => ({
        selects: Array.from(document.querySelectorAll("select")).map(
            (x) => x.value,
        ),
        output: document.querySelector("output")!.textContent,
        shape: Array.from((window as any).fixture.shape()),
    }));
}

test.beforeEach(async ({ page }) => {
    await page.goto(PAGE);
    await page.waitForFunction(() => "fixtures" in window);
    await page.evaluate(() => {
        const fixtures = (window as any).fixtures;
        (window as any).fixture = new fixtures.SelectFixture(document.body);
    });
});

test.describe("F4 selects editing one shape", () => {
    test("each select shows its field", async ({ page }) => {
        expect(await values(page)).toEqual({
            selects: ["1", "1", "1"],
            output: "1x1x1",
            shape: [1, 1, 1],
        });
    });

    test("a select built with its options shows its field", async ({
        page,
    }) => {
        const selects = await page.evaluate(() => {
            const section = document.createElement("section");
            document.body.appendChild(section);
            const fixtures = (window as any).fixtures;
            (window as any).second = fixtures.SelectFixture.showing(
                section,
                2,
                3,
                1,
            );

            return Array.from(section.querySelectorAll("select")).map(
                (x) => x.value,
            );
        });

        expect(selects).toEqual(["2", "3", "1"]);
    });

    test("a value among options added in the same commit is shown", async ({
        page,
    }) => {
        await page.evaluate(() => (window as any).fixture.resize(5, 5));
        expect(await values(page)).toEqual({
            selects: ["5", "1", "1"],
            output: "5x1x1",
            shape: [5, 1, 1],
        });
    });

    test("editing one field leaves the others as they were edited", async ({
        page,
    }) => {
        await page.locator('select[name="width"]').selectOption("2");
        await page.locator('select[name="height"]').selectOption("3");
        await page.locator('select[name="depth"]').selectOption("2");
        await page.locator('select[name="width"]').selectOption("3");
        expect(await values(page)).toEqual({
            selects: ["3", "3", "2"],
            output: "3x3x2",
            shape: [3, 3, 2],
        });
    });

    test("a write from outside reaches every select", async ({ page }) => {
        await page.locator('select[name="height"]').selectOption("2");
        await page.evaluate(() => (window as any).fixture.set(3, 1, 2));
        expect(await values(page)).toEqual({
            selects: ["3", "1", "2"],
            output: "3x1x2",
            shape: [3, 1, 2],
        });

        await page.locator('select[name="depth"]').selectOption("1");
        expect(await values(page)).toEqual({
            selects: ["3", "1", "1"],
            output: "3x1x1",
            shape: [3, 1, 1],
        });
    });

    test("the selects are created once", async ({ page }) => {
        const kept = await page.evaluate(() => {
            const before = Array.from(document.querySelectorAll("select"));
            (window as any).fixture.set(2, 2, 2);
            const after = Array.from(document.querySelectorAll("select"));
            return (
                before.length === 3 && before.every((x, i) => x === after[i])
            );
        });

        expect(kept).toBe(true);
    });
});
