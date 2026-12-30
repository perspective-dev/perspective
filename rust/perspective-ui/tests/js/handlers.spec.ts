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

async function log(page: any): Promise<string[]> {
    return await page.evaluate(() =>
        Array.from((window as any).fixtures.handlers_log()),
    );
}

test.beforeEach(async ({ page }) => {
    await page.goto(PAGE);
    await page.waitForFunction(() => "fixtures" in window);
    await page.evaluate(() => {
        const fixtures = (window as any).fixtures;
        const host = document.createElement("div");
        host.id = "host";
        document.body.append(host);
        const root = host.attachShadow({ mode: "open" });
        (window as any).fixture = new fixtures.HandlersFixture(root);
    });
});

test.describe("F5 handlers inside a shadow root", () => {
    test("mouseenter and mouseleave fire on the annotated element", async ({
        page,
    }) => {
        await page.mouse.move(600, 500);
        await log(page);
        await page.locator("#inner").hover();
        expect(await log(page)).toEqual(["mouseenter:outer"]);
        await page.mouse.move(600, 500);
        expect(await log(page)).toEqual(["mouseleave:outer"]);
    });

    test("current_target is the element the handler is written on", async ({
        page,
    }) => {
        await page.locator("#inner").hover();
        await log(page);
        await page.locator("#inner").click();
        expect(await log(page)).toEqual([
            "click-capture:outer",
            "click:inner",
            "click-target:root",
        ]);
    });

    test("a pointerdown handler can capture the pointer on its element", async ({
        page,
    }) => {
        await page.locator("#handle").hover();
        await log(page);
        await page.mouse.down();
        expect(await log(page)).toEqual(["pointerdown-captured:handle"]);
        await page.mouse.up();
    });

    test("no listener is left after the fixture is freed", async ({ page }) => {
        await page.locator("#inner").hover();
        await page.evaluate(() => (window as any).fixture.free());
        await log(page);
        await page.evaluate(() => {
            const root = document.querySelector("#host")!.shadowRoot!;
            root.dispatchEvent(new MouseEvent("click", { bubbles: true }));
        });

        expect(await log(page)).toEqual([]);
        const children = await page.evaluate(
            () =>
                document.querySelector("#host")!.shadowRoot!.childNodes.length,
        );

        expect(children).toBe(0);
    });
});
