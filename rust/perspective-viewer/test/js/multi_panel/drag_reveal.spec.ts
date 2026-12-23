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
import { armInvariants, assertCoherent } from "./harness.ts";

const TABLE = "load-viewer-csv";

const CONFIG = {
    layout: {
        type: "split-layout",
        orientation: "horizontal",
        sizes: [0.5, 0.5],
        children: [
            { type: "tab-layout", tabs: ["one", "two"], selected: 0 },
            { type: "tab-layout", tabs: ["three"], selected: 0 },
        ],
    },
    panels: Object.fromEntries(
        ["one", "two", "three"].map((name) => [
            name,
            { table: TABLE, title: name, plugin: "Datagrid" },
        ]),
    ),
};

test.beforeEach(async ({ page }) => {
    await page.goto("/rust/perspective-viewer/test/html/superstore-all.html");
    await page.evaluate(async () => {
        while (!window["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });
});

armInvariants(test);

for (const end of ["drop", "return"]) {
    test(`dragging a panel off of a stack draws the panel it reveals before the ${end}`, async ({
        page,
    }) => {
        await page.evaluate(async (config) => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            await viewer.restoreWorkspace(config);
            await viewer.flush();
        }, CONFIG);

        const cells = page.locator(
            'perspective-viewer > [slot="two"] regular-table td',
        );

        await expect(cells).toHaveCount(0);
        const tab = page.locator('perspective-viewer-tab[slot="tab-one"]');
        const revealed = page.locator('perspective-viewer-tab[slot="tab-two"]');
        await expect(revealed).not.toHaveClass(/visible/);
        const from = (await tab.boundingBox())!;
        const x = from.x + 40;
        const y = from.y + from.height / 2;
        const home = (await page
            .locator('perspective-viewer > [slot="one"]')
            .boundingBox())!;

        const target = (await page
            .locator('perspective-viewer > [slot="three"]')
            .boundingBox())!;

        await page.mouse.move(x, y);
        await page.mouse.down();
        await page.mouse.move(
            target.x + target.width / 2,
            target.y + target.height - 20,
            { steps: 5 },
        );

        await expect(cells.first()).toBeVisible();
        await expect(revealed).toHaveClass(/visible/);
        if (end === "return") {
            await page.mouse.move(
                home.x + home.width / 2,
                home.y + home.height / 2,
                { steps: 5 },
            );
        }

        await page.mouse.up();
        await expect(
            page.locator("perspective-viewer regular-layout-frame.overlay"),
        ).toHaveCount(0);

        await expect(revealed).toHaveClass(
            end === "drop" ? /visible/ : /^(?!.*visible)/,
        );

        await assertCoherent(page);
    });
}
