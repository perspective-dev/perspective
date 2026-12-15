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
import { TABLE, restoreWorkspace, saveWorkspace } from "../derived/helpers.ts";
import { armInvariants } from "./harness.ts";

test.beforeEach(async ({ page }) => {
    await page.goto("/rust/perspective-viewer/test/html/superstore.html");
    await page.evaluate(async () => {
        while (!window["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });
});

armInvariants(test);

async function openSettings(page) {
    await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer") as any;
        await viewer.restore({ settings: true });
        await viewer.flush();
    });
}

async function twoPanelsSecondActive(page) {
    await restoreWorkspace(page, {
        panels: {
            one: { table: TABLE, plugin: "Debug" },
            two: { table: TABLE, plugin: "Debug", group_by: ["Region"] },
        },
    });

    await openSettings(page);
    await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer") as any;
        await viewer.setActivePanel("two");
    });
}

async function menuLabels(page) {
    return await page
        .locator("perspective-context-menu .context-menu-label")
        .allTextContents();
}

test.describe("Viewer-wide context menu", () => {
    test("a right-click leaves the active panel and offers Panel Settings", async ({
        page,
    }) => {
        await restoreWorkspace(page, {
            layout: {
                type: "split-layout",
                orientation: "horizontal",
                sizes: [0.5, 0.5],
                children: [
                    { type: "tab-layout", tabs: ["one"], selected: 0 },
                    { type: "tab-layout", tabs: ["two"], selected: 0 },
                ],
            },
            panels: {
                one: { table: TABLE, plugin: "Debug" },
                two: { table: TABLE, plugin: "Debug" },
            },
        });

        await openSettings(page);
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer") as any;
            await viewer.setActivePanel("two");
        });

        await page
            .locator('perspective-viewer perspective-viewer-plugin[slot="one"]')
            .click({ button: "right" });

        const menu = page.locator("perspective-context-menu");
        await menu.waitFor();
        expect(
            await page.evaluate(() =>
                (
                    document.querySelector("perspective-viewer") as any
                ).getActivePanel(),
            ),
        ).toBe("two");

        await menu
            .locator(".context-menu-item", { hasText: "Panel Settings" })
            .click();

        await expect
            .poll(async () =>
                page.evaluate(() =>
                    (
                        document.querySelector("perspective-viewer") as any
                    ).getActivePanel(),
                ),
            )
            .toBe("one");
    });

    test("a status bar right-click offers New and closing the panel settings", async ({
        page,
    }) => {
        await twoPanelsSecondActive(page);
        await page
            .locator("perspective-viewer #status_bar")
            .click({ button: "right" });

        const menu = page.locator("perspective-context-menu");
        await menu.waitFor();
        expect(await menuLabels(page)).toEqual(["New", "Close Panel Settings"]);
        await menu
            .locator(".context-menu-item", { hasText: "Close Panel Settings" })
            .click();

        await expect(
            page.locator("perspective-viewer #settings_panel"),
        ).toHaveCount(0);

        expect(Object.keys((await saveWorkspace(page)).panels)).toEqual([
            "one",
            "two",
        ]);
    });

    test("a settings sidebar right-click offers Duplicate only on an active column", async ({
        page,
    }) => {
        await twoPanelsSecondActive(page);
        await page
            .locator("perspective-viewer #top_panel")
            .click({ button: "right", position: { x: 5, y: 5 } });

        const menu = page.locator("perspective-context-menu");
        await menu.waitFor();
        expect(await menuLabels(page)).toEqual(["New", "Close Panel Settings"]);
        await page.keyboard.press("Escape");
        await expect(menu).toHaveCount(0);
        await page
            .locator(
                "perspective-viewer #active-columns .column-selector-column",
            )
            .first()
            .click({ button: "right", position: { x: 10, y: 10 } });

        await menu.waitFor();
        expect(await menuLabels(page)).toEqual([
            "Duplicate",
            "New",
            "Close Panel Settings",
        ]);
    });

    test("a workspace sidebar right-click offers New and closing the workspace settings", async ({
        page,
    }) => {
        await twoPanelsSecondActive(page);
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer") as any;
            await viewer.toggleWorkspaceConfig(true);
        });

        await page
            .locator("perspective-viewer #workspace_panel_header")
            .click({ button: "right" });

        const menu = page.locator("perspective-context-menu");
        await menu.waitFor();
        expect(await menuLabels(page)).toEqual([
            "New",
            "Close Workspace Settings",
        ]);

        await menu
            .locator(".context-menu-item", {
                hasText: "Close Workspace Settings",
            })
            .click();

        await expect(
            page.locator("perspective-viewer #workspace_panel"),
        ).toHaveCount(0);

        await expect(
            page.locator("perspective-viewer #settings_panel"),
        ).toHaveCount(1);
    });

    test("a column settings divider right-click offers New and closing the column settings", async ({
        page,
    }) => {
        await twoPanelsSecondActive(page);
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer") as any;
            await viewer.restore({
                expressions: { Double: '"Sales" * 2' },
                columns: ["Double", "Sales"],
            });

            await viewer.toggleColumnSettings("Double");
            await viewer.flush();
        });

        await page
            .locator("perspective-viewer #modal_panel > .split-panel-divider")
            .click({ button: "right" });

        const menu = page.locator("perspective-context-menu");
        await menu.waitFor();
        expect(await menuLabels(page)).toEqual([
            "New",
            "Close Column Settings",
        ]);

        await menu
            .locator(".context-menu-item", { hasText: "Close Column Settings" })
            .click();

        await expect(
            page.locator("perspective-viewer #modal_panel"),
        ).toHaveCount(0);

        await expect(
            page.locator("perspective-viewer #settings_panel"),
        ).toHaveCount(1);
    });

    test("a settings divider right-click offers New and closing the panel settings", async ({
        page,
    }) => {
        await twoPanelsSecondActive(page);
        await page
            .locator("perspective-viewer #app_panel > .split-panel-divider")
            .click({ button: "right" });

        await page.locator("perspective-context-menu").waitFor();
        expect(await menuLabels(page)).toEqual(["New", "Close Panel Settings"]);
    });

    test("a right-click on an editable input opens no menu", async ({
        page,
    }) => {
        await openSettings(page);
        await page.locator("perspective-viewer #debug_tabbar_tab").click();
        const textarea = page.locator(
            "perspective-viewer #debug-panel-editor textarea",
        );

        await textarea.waitFor();
        await textarea.click({ button: "right" });
        await expect(page.locator("perspective-context-menu")).toHaveCount(0);
    });

    test("a right-click inside the open menu does not stack menus", async ({
        page,
    }) => {
        await page
            .locator("perspective-viewer perspective-viewer-plugin")
            .first()
            .click({ button: "right" });

        const menu = page.locator("perspective-context-menu");
        await menu.waitFor();
        await menu
            .locator(".context-menu-item", { hasText: "Duplicate" })
            .click({ button: "right" });

        await expect(page.locator("perspective-context-menu")).toHaveCount(1);
        await expect(
            menu.locator(".context-menu-item", { hasText: "Duplicate" }),
        ).toBeVisible();
    });

    test("a held touch opens the menu", async ({ page }) => {
        const body = page
            .locator("perspective-viewer perspective-viewer-plugin")
            .first();

        const box = (await body.boundingBox())!;
        const touch = {
            pointerType: "touch",
            pointerId: 9,
            isPrimary: true,
            clientX: box.x + 50,
            clientY: box.y + 50,
        };

        await body.dispatchEvent("pointerdown", touch);
        await body.dispatchEvent("pointermove", {
            ...touch,
            clientY: touch.clientY + 40,
        });

        await page.waitForTimeout(700);
        await expect(page.locator("perspective-context-menu")).toHaveCount(0);
        await body.dispatchEvent("pointerup", touch);
        await body.dispatchEvent("pointerdown", touch);
        await page.locator("perspective-context-menu").waitFor();
        expect(await menuLabels(page)).toContain("Duplicate");
    });
});
