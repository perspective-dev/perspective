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
    await page.addInitScript(() => {
        (window as any).__PSP_RENDER_TRACE__ = true;
    });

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

async function takeRenders(page): Promise<Record<string, number>> {
    return await page.evaluate(() => {
        const renders: Record<string, number> = {};
        for (const mark of performance.getEntriesByType("mark")) {
            if (mark.name.startsWith("psp-render:")) {
                const name = mark.name.slice("psp-render:".length);
                renders[name] = (renders[name] ?? 0) + 1;
                performance.clearMarks(mark.name);
            }
        }

        return renders;
    });
}

test("an appended row renders at most two components per tab with the settings and workspace sidebars open over two panels", async ({
    page,
}) => {
    test.skip(
        !process.env.PSP_DEBUG,
        "Render tracing is compiled out of release builds",
    );

    const panels = await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.addPanel({ table: "load-viewer-csv" });
        await viewer.restore({ settings: true });
        await viewer.toggleWorkspaceConfig(true);
        await viewer.flush();
        return viewer.getPanelNames().length;
    });

    expect(panels).toBe(2);
    await expect(
        page.locator("perspective-viewer #settings_panel"),
    ).toBeVisible();

    await expect(
        page.locator("perspective-viewer #workspace_panel"),
    ).toBeVisible();

    const rows = page.locator("perspective-viewer-tab #rows");
    const counted = async (count: number) => {
        const text = await rows.allTextContents();
        return text.length > 0 && text.every((x) => x.startsWith(`${count} `));
    };

    await expect.poll(() => counted(99)).toBe(true);
    await page.waitForTimeout(400);
    const setup = await takeRenders(page);
    const tabs = await rows.count();
    expect(Object.keys(setup).length).toBeGreaterThan(2 * tabs);

    for (let i = 1; i <= 3; i++) {
        await page.evaluate(async (i) => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const table = await viewer.getTable();
            await table.update([{ "Row ID": 100000 + i }]);
        }, i);

        await expect.poll(() => counted(99 + i)).toBe(true);
    }

    await page.waitForTimeout(400);
    const renders = await takeRenders(page);
    expect(Object.keys(renders).length).toBeGreaterThan(0);
    expect(Object.keys(renders).length).toBeLessThanOrEqual(2 * tabs);
});
