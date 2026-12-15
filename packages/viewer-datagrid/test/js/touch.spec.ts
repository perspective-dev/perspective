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

interface Point {
    x: number;
    y: number;
}

const GRID = "perspective-viewer-datagrid regular-table";

async function center(page: Page, selector: string): Promise<Point> {
    const box = (await page.locator(selector).first().boundingBox())!;
    return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

async function touchDrag(
    page: Page,
    from: Point,
    to: Point,
    hold = 0,
): Promise<void> {
    const cdp = await page.context().newCDPSession(page);
    const send = (type: any, touchPoints: Point[]) =>
        cdp.send("Input.dispatchTouchEvent", { type, touchPoints });

    await send("touchStart", [from]);
    await page.waitForTimeout(hold);
    for (let i = 1; i <= 5; i++) {
        await send("touchMove", [
            {
                x: from.x + ((to.x - from.x) * i) / 5,
                y: from.y + ((to.y - from.y) * i) / 5,
            },
        ]);

        await page.waitForTimeout(30);
    }

    await send("touchEnd", []);
}

test.describe("Datagrid touch", () => {
    test.use({ hasTouch: true });
    test.skip(
        ({ browserName }) => browserName !== "chromium",
        "touch drags are dispatched over CDP",
    );

    test.beforeEach(async ({ page }) => {
        await page.goto("/tools/test/src/html/basic-test.html");
        await page.evaluate(async () => {
            while (!(window as any)["__TEST_PERSPECTIVE_READY__"]) {
                await new Promise((x) => setTimeout(x, 10));
            }
        });
    });

    test("a touch drag resizes a column", async ({ page }) => {
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer") as any;
            await viewer.restore({ columns: ["Region", "State"] });
            await viewer.flush();
        });

        const handle = await center(
            page,
            `${GRID} thead tr:last-of-type th .rt-column-resize`,
        );

        await touchDrag(page, handle, { x: handle.x + 80, y: handle.y });
        await page.waitForFunction(async () => {
            const viewer = document.querySelector("perspective-viewer") as any;
            const { columns_config } = await viewer.save();
            return columns_config?.Region?.column_size_override > 0;
        });
    });

    test("a held touch drag selects a region", async ({ page }) => {
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer") as any;
            await viewer.restore({
                columns: ["Region", "State", "City"],
                plugin_config: { edit_mode: "SELECT_REGION" },
            });

            await viewer.flush();
        });

        const from = await center(
            page,
            `${GRID} tbody tr:nth-child(1) td:nth-of-type(1)`,
        );

        const to = await center(
            page,
            `${GRID} tbody tr:nth-child(3) td:nth-of-type(2)`,
        );

        await touchDrag(page, from, to, 700);
        await expect(page.locator(`${GRID} td.psp-select-region`)).toHaveCount(
            6,
        );

        await expect(page.locator("perspective-context-menu")).toHaveCount(0);
    });
});
