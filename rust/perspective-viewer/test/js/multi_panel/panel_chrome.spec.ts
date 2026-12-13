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

// The panel-count chrome (`single`/`multi` frame classes, tab
// closable/draggable) must flip ON THE LAYOUT COMMIT that changes the
// placed-panel count — with NO further interaction. It once stayed stale
// after a first Duplicate/New (both tabs kept `single` chrome) because the
// chrome derives from `inserted.len()` at render time, `reconcile` grows
// `inserted` AFTER that render, and the commit's `LayoutUpdated` only
// re-rendered on a hidden-tab delta — which a side-by-side insert never
// produces. Fixed by a rendered-count staleness check in
// `on_layout_updated`.

import { test, expect } from "../helpers.ts";
import { armInvariants, assertCoherent } from "./harness.ts";

const TABLE = "load-viewer-csv";

test.beforeEach(async ({ page }) => {
    await page.goto("/rust/perspective-viewer/test/html/superstore.html");
    await page.evaluate(async () => {
        while (!window["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });
});

armInvariants(test);

function singleFrames(page) {
    return page.locator("regular-layout-frame.single");
}

function frames(page) {
    return page.locator("regular-layout-frame");
}

test.describe("Panel-count chrome", () => {
    test("Duplicate flips single→multi with no further interaction", async ({
        page,
    }) => {
        await expect(singleFrames(page)).toHaveCount(1);

        const viewer = page.locator("perspective-viewer");
        await viewer
            .locator("perspective-viewer-plugin")
            .first()
            .click({ button: "right" });

        const menu = page.locator("perspective-context-menu");
        await menu.waitFor();
        await menu
            .locator(".context-menu-item", { hasText: "Duplicate" })
            .click();

        await page.waitForFunction(
            () =>
                // @ts-ignore
                document.querySelector("perspective-viewer")!.getPanelNames()
                    .length === 2,
        );

        // The flip must arrive with the commit itself — deliberately NO
        // clicks/activation between the menu action and these assertions.
        await expect(frames(page)).toHaveCount(2);
        await expect(singleFrames(page)).toHaveCount(0);
        await assertCoherent(page);
    });

    test("'New' flips single→multi with no further interaction", async ({
        page,
    }) => {
        await expect(singleFrames(page)).toHaveCount(1);

        const viewer = page.locator("perspective-viewer");
        await viewer
            .locator("perspective-viewer-plugin")
            .first()
            .click({ button: "right" });

        const menu = page.locator("perspective-context-menu");
        await menu.waitFor();
        const new_item = menu.locator(".context-menu-item.has-submenu", {
            hasText: "New",
        });

        await new_item.hover();
        await new_item
            .locator(".context-menu-submenu .dropdown-menu-item", {
                hasText: TABLE,
            })
            .click();

        await page.waitForFunction(
            () =>
                // @ts-ignore
                document.querySelector("perspective-viewer")!.getPanelNames()
                    .length === 2,
        );

        await expect(frames(page)).toHaveCount(2);
        await expect(singleFrames(page)).toHaveCount(0);
        await assertCoherent(page);
    });

    test("addPanel flips single→multi; removePanel flips the survivor back", async ({
        page,
    }) => {
        await expect(singleFrames(page)).toHaveCount(1);
        const added = await page.evaluate(async (table) => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            return await viewer.addPanel({ table });
        }, TABLE);

        await expect(frames(page)).toHaveCount(2);
        await expect(singleFrames(page)).toHaveCount(0);

        await page.evaluate(async (id) => {
            // @ts-ignore
            await document.querySelector("perspective-viewer")!.removePanel(id);
        }, added);

        await expect(frames(page)).toHaveCount(1);
        await expect(singleFrames(page)).toHaveCount(1);
        await assertCoherent(page);
    });
});

test.describe("Panel chrome theme variables", () => {
    test("padding and line width set the frame padding and separator", async ({
        page,
    }) => {
        const chrome = await page.evaluate(() => {
            const viewer =
                document.querySelector<HTMLElement>("perspective-viewer")!;

            viewer.style.setProperty("--psp-layout--padding", "6px");
            viewer.style.setProperty("--psp-layout--line-width", "3px");
            const frame = getComputedStyle(
                viewer.shadowRoot!.querySelector("regular-layout-frame")!,
            );

            const plugin = getComputedStyle(
                viewer.querySelector(
                    ":scope > [slot]:not([slot^='tab-']):not([slot='modal'])",
                )!,
            );

            return {
                top: frame.paddingTop,
                right: frame.paddingRight,
                line: plugin.outlineWidth,
                offset: plugin.outlineOffset,
            };
        });

        expect(chrome).toEqual({
            top: "9px",
            right: "6px",
            line: "3px",
            offset: "6px",
        });
    });

    test("a gap gives each panel its own border and radius", async ({
        page,
    }) => {
        const frame = await page.evaluate(() => {
            const viewer =
                document.querySelector<HTMLElement>("perspective-viewer")!;

            const measure = () => {
                const style = getComputedStyle(
                    viewer.shadowRoot!.querySelector("regular-layout-frame")!,
                );

                return [
                    style.borderRightWidth,
                    style.marginLeft,
                    style.borderTopLeftRadius,
                ];
            };

            viewer.style.setProperty("--psp-layout--border-radius", "8px");
            const shared = measure();
            viewer.style.setProperty("--psp-layout--gap", "6px");
            return { shared, framed: measure() };
        });

        expect(frame).toEqual({
            shared: ["0px", "0px", "0px"],
            framed: ["1px", "6px", "8px"],
        });
    });

    test("a themed front tab takes its title color from the variable", async ({
        page,
    }) => {
        const color = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            await viewer.restore({ theme: "Pro Light", title: "Title" });
            const tab = viewer.querySelector("perspective-viewer-tab")!;
            tab.style.setProperty(
                "--psp-panel-tab--selected--color",
                "rgb(1, 2, 3)",
            );

            return getComputedStyle(
                tab.shadowRoot!.querySelector(".psp-tab-title")!,
            ).color;
        });

        expect(color).toEqual("rgb(1, 2, 3)");
    });

    test("icons take the icon color variable and fall back to the text color", async ({
        page,
    }) => {
        const colors = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            await viewer.restore({ settings: true });
            const icon = viewer.shadowRoot!.querySelector(".type-icon")!;
            const measure = () => getComputedStyle(icon).backgroundColor;
            viewer.style.setProperty("--psp--color", "rgb(4, 5, 6)");
            const fallback = measure();
            viewer.style.setProperty("--psp-icon--color", "rgb(1, 2, 3)");
            return { fallback, themed: measure() };
        });

        expect(colors).toEqual({
            fallback: "rgb(4, 5, 6)",
            themed: "rgb(1, 2, 3)",
        });
    });

    test("an inverted hover takes the inverted color variables", async ({
        page,
    }) => {
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            await viewer.restore({ settings: true });
            viewer.style.setProperty(
                "--psp-inverted--background-color",
                "rgb(1, 2, 3)",
            );

            viewer.style.setProperty("--psp-inverted--color", "rgb(4, 5, 6)");
        });

        const target = page.locator(
            "perspective-viewer #status_bar .hover-target",
            { has: page.locator("#export") },
        );

        await target.hover();
        await expect(target).toHaveCSS("background-color", "rgb(1, 2, 3)");
        await expect(target.locator("#export")).toHaveCSS(
            "color",
            "rgb(4, 5, 6)",
        );
    });
});
