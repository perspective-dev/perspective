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

import { test, expect, PageView } from "@perspective-dev/test";
import {
    ACTIVE_DRAG,
    INACTIVE_DRAG,
    localDrag,
} from "../dragdrop/dragdrop_test_utils";

const ACTIVE_COLUMN = "#active-columns .column-selector-column";

test.beforeEach(async ({ page }) => {
    await page.goto(
        "/rust/perspective-viewer/test/html/column-aggregate-hints.html",
    );
    await page.evaluate(async () => {
        while (!(window as any)["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });
});

test.describe("Column slot aggregate hints", () => {
    test("a column dropped on a hinted slot takes the slot's aggregate", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({ settings: true, columns: ["Sales", "Profit"] });
        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        const source = view.container.locator(INACTIVE_DRAG).first();
        const target = view.container.locator(ACTIVE_COLUMN).nth(1);
        await localDrag(page, source, target);
        await configUpdated();
        const config = await view.save();
        expect(config.columns.slice(0, 2)).toEqual(["Sales", "Category"]);
        expect(config.aggregates).toEqual({ Category: "last" });
    });

    test("a moved column takes its new slot's aggregate unless its own was chosen", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            columns: ["Sales", "Profit"],
            aggregates: { Sales: "median", Profit: "avg" },
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        const source = view.container.locator(ACTIVE_DRAG).first();
        const target = view.container.locator(ACTIVE_COLUMN).nth(1);
        await localDrag(page, source, target);
        await configUpdated();
        const config = await view.save();
        expect(config.columns.slice(0, 2)).toEqual(["Profit", "Sales"]);
        expect(config.aggregates).toEqual({ Sales: "last", Profit: "avg" });
    });

    test("a duplicate takes the aggregate of the slot it lands in", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            columns: ["Sales", "Profit"],
            aggregates: { Sales: "median" },
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        const source = view.container.locator(ACTIVE_DRAG).first();
        const target = view.container.locator(ACTIVE_COLUMN).nth(1);
        await page.keyboard.down("Shift");
        await localDrag(page, source, target);
        await page.keyboard.up("Shift");
        await configUpdated();
        const config = await view.save();
        expect(config.columns.slice(0, 2)).toEqual(["Sales", "Sales 1"]);
        expect(config.aggregates).toEqual({
            Sales: "median",
            "Sales 1": "last",
        });
    });

    test("a column added to a hinted slot loses the aggregate it had", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            columns: ["Sales", "Profit"],
            aggregates: { Sales: "avg" },
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        const source = view.container.locator(ACTIVE_DRAG).first();
        const target = view.container.locator(ACTIVE_COLUMN).nth(1);
        await page.keyboard.down("Shift");
        await localDrag(page, source, target);
        await page.keyboard.up("Shift");
        await configUpdated();
        const config = await view.save();
        expect(config.columns.slice(0, 2)).toEqual(["Sales", "Sales 1"]);
        expect(config.aggregates).toEqual({
            Sales: "avg",
            "Sales 1": "last",
        });
    });

    test("Fill Empty gives each empty named slot a duplicate with its aggregate", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({ settings: true, columns: ["Sales"] });
        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        const column = view.container.locator(ACTIVE_COLUMN).first();
        await column.click({ button: "right", position: { x: 10, y: 10 } });
        const menu = page.locator("perspective-context-menu");
        await menu.waitFor();
        await menu
            .locator(".context-menu-item", { hasText: "Fill Empty" })
            .click();

        await configUpdated();
        const config = await view.save();
        expect(config.columns).toEqual(["Sales", "Sales 1", "Sales 2"]);
        expect(config.expressions).toEqual({
            "Sales 1": '"Sales"',
            "Sales 2": '"Sales"',
        });

        expect(config.aggregates).toEqual({ "Sales 1": "last" });
        await column.click({ button: "right", position: { x: 10, y: 10 } });
        await menu.waitFor();
        await expect(
            menu.locator(".context-menu-item", { hasText: "Duplicate" }),
        ).toHaveCount(1);

        await expect(
            menu.locator(".context-menu-item", { hasText: "Fill Empty" }),
        ).toHaveCount(0);
    });

    test("an aggregate the server does not offer leaves the default", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            columns: ["Sales", "Profit", "Quantity"],
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        const source = view.container.locator(INACTIVE_DRAG).first();
        const target = view.container.locator(ACTIVE_COLUMN).nth(2);
        await localDrag(page, source, target);
        await configUpdated();
        const config = await view.save();
        expect(config.columns.slice(0, 3)).toEqual([
            "Sales",
            "Profit",
            "Category",
        ]);

        expect(config.aggregates).toEqual({});
    });
});
