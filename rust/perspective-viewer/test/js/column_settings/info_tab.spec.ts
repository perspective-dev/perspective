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

import { test, expect, PageView } from "../helpers.ts";

const DESCRIPTION = "**Gross** sales in USD\n\n- before returns";

test.beforeEach(async ({ page }) => {
    await page.goto("/rust/perspective-viewer/test/html/superstore-debug.html");
    await page.evaluate(async () => {
        while (!(window as any)["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });

    await page.evaluate(async (description) => {
        const viewer = document.querySelector("perspective-viewer") as any;
        const table = await viewer.getTable();
        const client = await table.get_client();
        const view = await table.view();
        const arrow = await view.to_arrow();
        await view.delete();
        const described = await client.table(arrow, {
            name: "superstore_described",
            metadata: {
                description,
                columns: { Sales: { description }, City: { description } },
            },
        });

        await viewer.load(described);
    }, DESCRIPTION);
});

test.describe("Column settings Info tab", () => {
    test("a described column renders its description as markdown", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            plugin: "Debug Styled",
            columns: ["Sales", "Profit"],
        });

        const sales =
            await view.settingsPanel.activeColumns.getColumnByName("Sales");

        await expect(sales.editBtn).toHaveClass(/has-info/);
        await view.assureColumnSettingsOpen(sales);
        const sidebar = view.columnSettingsSidebar;
        expect(await sidebar.getTabs()).toEqual(["Style", "Info"]);
        expect(await sidebar.getSelectedTab()).toBe("Style");
        await sidebar.openTab("Info");
        const info = sidebar.container.locator("#info-tab");
        await expect(info.locator("strong")).toHaveText("Gross");
        await expect(info.locator("li")).toHaveText("before returns");
    });

    test("a column without a description has no Info tab", async ({ page }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            plugin: "Debug Styled",
            columns: ["Sales", "Profit"],
        });

        const profit =
            await view.settingsPanel.activeColumns.getColumnByName("Profit");

        await expect(profit.editBtn).not.toHaveClass(/has-info/);
        await view.assureColumnSettingsOpen(profit);
        expect(await view.columnSettingsSidebar.getTabs()).toEqual(["Style"]);
    });

    test("an inactive column opens its settings only when described", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            plugin: "Debug Styled",
            columns: ["Profit"],
        });

        const inactive = view.settingsPanel.inactiveColumns;
        const state = await inactive.getColumnByName("State");
        await expect(state.editBtn).toHaveClass(/disabled/);
        const city = await inactive.getColumnByName("City");
        await expect(city.editBtn).not.toHaveClass(/disabled/);
        await city.editBtn.click();
        const sidebar = view.columnSettingsSidebar;
        await sidebar.container.waitFor({ state: "visible" });
        expect(await sidebar.getTabs()).toEqual(["Info"]);
        expect(await sidebar.getSelectedTab()).toBe("Info");
        await expect(city.editBtn).toHaveClass(/is-editing/);
    });

    test("a plugin without column styles opens a described column on Info", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            plugin: "Debug Alt",
            columns: ["Sales", "Profit"],
        });

        const sales =
            await view.settingsPanel.activeColumns.getColumnByName("Sales");

        await view.assureColumnSettingsOpen(sales);
        const sidebar = view.columnSettingsSidebar;
        expect(await sidebar.getTabs()).toEqual(["Info"]);
        expect(await sidebar.getSelectedTab()).toBe("Info");
    });
});
