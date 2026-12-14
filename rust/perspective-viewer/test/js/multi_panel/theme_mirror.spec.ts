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
import { armInvariants } from "./harness.ts";

const TABLE = "load-viewer-csv";

test.beforeEach(async ({ page }) => {
    await page.goto("/rust/perspective-viewer/test/html/superstore.html");
    await page.evaluate(async () => {
        while (!window["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });

    await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.resetThemes(["Pro Light", "Pro Dark"]);
    });
});

armInvariants(test);

const hostTheme = (page) =>
    page.evaluate(() =>
        document.querySelector("perspective-viewer")!.getAttribute("theme"),
    );

test("restore({theme}) themes the panel and leaves the host on the workspace theme", async ({
    page,
}) => {
    const result = await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.restore({ theme: "Pro Dark" });
        const tab = viewer.querySelector("perspective-viewer-tab")!;
        return {
            host: viewer.getAttribute("theme"),
            tab: tab.getAttribute("theme"),
            saved: (await viewer.save()).theme,
        };
    });

    expect(result).toEqual({
        host: "Pro Light",
        tab: "Pro Dark",
        saved: "Pro Dark",
    });
});

test("reset(true) returns a themed panel to the workspace theme", async ({
    page,
}) => {
    const result = await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.restore({ theme: "Pro Dark" });
        await viewer.reset(true);
        await viewer.flush();
        const plugin = viewer.querySelector("perspective-viewer-plugin")!;
        const tab = viewer.querySelector("perspective-viewer-tab")!;
        return {
            host: viewer.getAttribute("theme"),
            plugin: plugin.getAttribute("theme"),
            tab: tab.getAttribute("theme"),
            saved: (await viewer.save()).theme,
        };
    });

    expect(result).toEqual({
        host: "Pro Light",
        plugin: "Pro Light",
        tab: "Pro Light",
        saved: undefined,
    });
});

test("tab activation leaves the host on the workspace theme", async ({
    page,
}) => {
    await page.evaluate(async (table) => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.restoreWorkspace({
            layout: { type: "tab-layout", tabs: ["one", "two"], selected: 0 },
            panels: {
                one: { table, title: "One", theme: "Pro Dark" },
                two: { table, title: "Two" },
            },
        });
    }, TABLE);

    const [one, two] = await page.evaluate(() => {
        const viewer = document.querySelector("perspective-viewer")!;
        const tree = (
            viewer.shadowRoot!.querySelector("regular-layout") as any
        ).save();
        return tree.tabs;
    });

    await expect.poll(() => hostTheme(page)).toBe("Pro Light");
    await page.locator(`perspective-viewer-tab[slot="tab-${two}"]`).click();
    await expect.poll(() => hostTheme(page)).toBe("Pro Light");
    await page.locator(`perspective-viewer-tab[slot="tab-${one}"]`).click();
    await expect.poll(() => hostTheme(page)).toBe("Pro Light");
});

test("restoreWorkspace({theme}) themes the host and the panels that follow it", async ({
    page,
}) => {
    const result = await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        const tab = viewer.querySelector("perspective-viewer-tab")!;
        const unset = (await viewer.saveWorkspace()).theme;
        await viewer.restoreWorkspace({ theme: "Pro Dark" });
        const set = {
            host: viewer.getAttribute("theme"),
            tab: tab.getAttribute("theme"),
            panel: "theme" in (await viewer.save()),
            saved: (await viewer.saveWorkspace()).theme,
        };

        await viewer.restoreWorkspace({ theme: null });
        return {
            unset,
            set,
            reset: {
                host: viewer.getAttribute("theme"),
                tab: tab.getAttribute("theme"),
                saved: (await viewer.saveWorkspace()).theme,
            },
        };
    });

    expect(result).toEqual({
        unset: undefined,
        set: {
            host: "Pro Dark",
            tab: "Pro Dark",
            panel: false,
            saved: "Pro Dark",
        },
        reset: { host: "Pro Light", tab: "Pro Light", saved: undefined },
    });
});

test("a panel with a theme of its own ignores the workspace theme", async ({
    page,
}) => {
    const result = await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        const tab = viewer.querySelector("perspective-viewer-tab")!;
        await viewer.restore({ theme: "Pro Light" });
        await viewer.restoreWorkspace({ theme: "Pro Dark" });
        return {
            host: viewer.getAttribute("theme"),
            tab: tab.getAttribute("theme"),
            saved: (await viewer.save()).theme,
        };
    });

    expect(result).toEqual({
        host: "Pro Dark",
        tab: "Pro Light",
        saved: "Pro Light",
    });
});

test("a new panel follows the workspace theme", async ({ page }) => {
    const result = await page.evaluate(async (table) => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.restoreWorkspace({
            theme: "Pro Dark",
            layout: { type: "tab-layout", tabs: ["one"], selected: 0 },
            panels: { one: { table } },
        });

        const config = await viewer.saveWorkspace();
        return {
            saved: Object.values(config.panels).map((x: any) => "theme" in x),
            tab: viewer
                .querySelector("perspective-viewer-tab")!
                .getAttribute("theme"),
        };
    }, TABLE);

    expect(result).toEqual({ saved: [false], tab: "Pro Dark" });
});

test("the theme menu sets the workspace theme, and a panel's own theme or none", async ({
    page,
}) => {
    await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.restore({ settings: true });
    });

    const button = page.locator("perspective-viewer #status_bar #theme");
    const menu = page.locator("perspective-theme-menu");
    const savedTheme = () =>
        page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            return (await viewer.save()).theme;
        });

    const items = menu.locator(".theme-menu-item");
    const interfaceTarget = menu.locator(
        '.theme-menu-target[data-label="theme-interface"]',
    );

    const panelTarget = menu.locator(
        '.theme-menu-target[data-label="theme-panel"]',
    );

    await button.click();
    await expect(items).toHaveText(["Pro Dark"]);
    await items.first().click();
    await expect.poll(savedTheme).toBe("Pro Dark");
    await button.click();
    await interfaceTarget.click();
    await expect(items).toHaveText(["Pro Dark"]);
    await items.first().click();
    await expect.poll(() => hostTheme(page)).toBe("Pro Dark");
    expect(await savedTheme()).toBe("Pro Dark");
    await button.click();
    await panelTarget.click();
    await expect(items).toHaveText(["Pro Dark", "Pro Light"]);
    await menu.locator(".theme-menu-item.pinned").click();
    await expect.poll(savedTheme).toBeUndefined();
    await button.click();
    await panelTarget.click();
    await expect(items).toHaveText(["Pro Light"]);
    await interfaceTarget.click();
    await expect(items).toHaveText(["Pro Dark"]);
    await menu.locator(".theme-menu-item.pinned").click();
    await expect.poll(() => hostTheme(page)).toBe("Pro Light");
    const saved = await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        return (await viewer.saveWorkspace()).theme;
    });

    expect(saved).toBeUndefined();
});

test("hovering an Interface theme previews it until the pointer leaves", async ({
    page,
}) => {
    await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.restore({ settings: true });
    });

    await page.locator("perspective-viewer #status_bar #theme").click();
    const menu = page.locator("perspective-theme-menu");
    const target = menu.locator(
        '.theme-menu-target[data-label="theme-interface"]',
    );

    await target.click();
    await menu.locator(".theme-menu-item", { hasText: "Pro Dark" }).hover();
    await expect.poll(() => hostTheme(page)).toBe("Pro Dark");
    await target.hover();
    await expect.poll(() => hostTheme(page)).toBe("Pro Light");
    const saved = await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        return (await viewer.saveWorkspace()).theme;
    });

    expect(saved).toBeUndefined();
});

test("an Interface theme is previewed once the pointer rests and reverted as soon as it leaves", async ({
    page,
}) => {
    await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.restore({ settings: true });
    });

    await page.locator("perspective-viewer #status_bar #theme").click();
    const menu = page.locator("perspective-theme-menu");
    await menu
        .locator('.theme-menu-target[data-label="theme-interface"]')
        .click();

    await expect(
        menu.locator(".theme-menu-item", { hasText: "Pro Dark" }),
    ).toBeVisible();

    const passed = await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")!;
        const themes: (string | null)[] = [];
        new MutationObserver(() => {
            themes.push(viewer.getAttribute("theme"));
        }).observe(viewer, { attributes: true, attributeFilter: ["theme"] });

        const row = [
            ...viewer
                .querySelector("perspective-theme-menu")!
                .shadowRoot!.querySelectorAll(".theme-menu-item"),
        ].find((x) => x.textContent === "Pro Dark")!;

        row.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
        await new Promise((x) => setTimeout(x, 100));
        row.dispatchEvent(
            new MouseEvent("mouseout", {
                bubbles: true,
                relatedTarget: document.body,
            }),
        );

        await new Promise((x) => setTimeout(x, 500));
        const passed = [...themes];
        row.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
        return passed;
    });

    expect(passed).toEqual([]);
    await expect.poll(() => hostTheme(page)).toBe("Pro Dark");
    const left = await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")!;
        const row = [
            ...viewer
                .querySelector("perspective-theme-menu")!
                .shadowRoot!.querySelectorAll(".theme-menu-item"),
        ].find((x) => x.textContent === "Pro Dark")!;

        row.dispatchEvent(
            new MouseEvent("mouseout", {
                bubbles: true,
                relatedTarget: document.body,
            }),
        );

        await new Promise((x) => setTimeout(x, 50));
        return viewer.getAttribute("theme");
    });

    expect(left).toBe("Pro Light");
});

test("under reduced motion a hovered theme is not previewed and a click still applies it", async ({
    page,
}) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.restore({ settings: true });
    });

    await page.locator("perspective-viewer #status_bar #theme").click();
    const menu = page.locator("perspective-theme-menu");
    await menu
        .locator('.theme-menu-target[data-label="theme-interface"]')
        .click();

    const row = menu.locator(".theme-menu-item", { hasText: "Pro Dark" });
    await row.hover();
    await page.waitForTimeout(600);
    expect(await hostTheme(page)).toBe("Pro Light");
    await row.click();
    await expect.poll(() => hostTheme(page)).toBe("Pro Dark");
});
