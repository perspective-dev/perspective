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

test.beforeEach(async ({ page }) => {
    await page.goto("/rust/perspective-viewer/test/html/superstore.html");
    await page.evaluate(async () => {
        while (!window["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });
});

test("a table update renders the tab counter but not the main panel or settings sidebar", async ({
    page,
}) => {
    await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.restore({ settings: true });
        await viewer.flush();
    });

    const rows = page.locator("perspective-viewer-tab #rows");
    await expect(rows).toHaveText(/^99 /);
    await page.evaluate(() => {
        const renders = { main: 0, settings: 0 };
        const query = Element.prototype.querySelectorAll;
        Element.prototype.querySelectorAll = function (selector: string) {
            renders.main += selector === ".psp-staging" ? 1 : 0;
            return query.call(this, selector);
        } as any;

        const rect = Element.prototype.getBoundingClientRect;
        Element.prototype.getBoundingClientRect = function () {
            renders.settings += this.id === "active-columns" ? 1 : 0;
            return rect.call(this);
        };

        (window as any).__RENDERS__ = renders;
    });

    for (let i = 1; i <= 3; i++) {
        await page.evaluate(async (i) => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const table = await viewer.getTable();
            await table.update([{ "Row ID": 100000 + i }]);
        }, i);

        await expect(rows).toHaveText(new RegExp(`^${99 + i} `));
    }

    await page.waitForTimeout(400);
    const renders = await page.evaluate(() => (window as any).__RENDERS__);
    expect(renders).toEqual({ main: 0, settings: 0 });
});
