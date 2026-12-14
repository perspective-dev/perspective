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

import { test, expect } from "../helpers.ts";

test.beforeEach(async ({ page }) => {
    await page.goto("/rust/perspective-viewer/test/html/superstore.html");
    await page.evaluate(async () => {
        while (!window["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });

    await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.restore({ plugin: "Debug", settings: true });
    });

    await page.locator("perspective-viewer #debug_tabbar_tab").click();
    await page
        .locator("perspective-viewer #debug-panel-editor textarea")
        .waitFor();
});

async function applyEdit(page: Page, edit: (config: any) => void) {
    const textarea = page.locator(
        "perspective-viewer #debug-panel-editor textarea",
    );

    const config = JSON.parse(await textarea.inputValue());
    edit(config);
    await textarea.fill(JSON.stringify(config, null, 2));
    await page.locator("perspective-viewer #debug-panel-apply").click();
    return textarea;
}

test.describe("DebugPanel validation", () => {
    test("an un-hosted table is a validation error and leaves the panel bound", async ({
        page,
    }) => {
        const textarea = await applyEdit(page, (config) => {
            config.table = "no-such-table";
        });

        await expect(
            page.locator("perspective-viewer #debug-panel-error"),
        ).toContainText('Unknown table "no-such-table"');

        const state = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const table = await viewer.getTable();
            return {
                table: (await viewer.save()).table,
                bound: await table.get_name(),
            };
        });

        expect(state.table).toBe("load-viewer-csv");
        expect(state.bound).toBe("load-viewer-csv");
        expect(await textarea.inputValue()).toContain("no-such-table");
        await expect(
            page.locator("perspective-viewer span#status"),
        ).not.toHaveClass(/pending|uninitialized|errored/);
    });

    test("a rejected config keeps the edit and its error in the panel", async ({
        page,
    }) => {
        const textarea = await applyEdit(page, (config) => {
            config.columns = ["no-such-column"];
        });

        await expect(
            page.locator("perspective-viewer #debug-panel-error"),
        ).toContainText("no-such-column");

        expect(await textarea.inputValue()).toContain("no-such-column");
        await expect(
            page.locator("perspective-viewer #debug-panel-apply"),
        ).toBeEnabled();

        const columns = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            return (await viewer.save()).columns;
        });

        expect(columns).not.toContain("no-such-column");
        await expect(
            page.locator("perspective-viewer span#status"),
        ).not.toHaveClass(/errored/);
    });

    test("a valid config applies and the editor refreshes to the applied config", async ({
        page,
    }) => {
        const textarea = await applyEdit(page, (config) => {
            config.group_by = ["State"];
        });

        await expect(
            page.locator("perspective-viewer #debug-panel-apply"),
        ).toBeDisabled();

        await expect(
            page.locator("perspective-viewer #debug-panel-error"),
        ).toHaveCount(0);

        const groupBy = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            return (await viewer.save()).group_by;
        });

        expect(groupBy).toEqual(["State"]);
        expect(JSON.parse(await textarea.inputValue()).group_by).toEqual([
            "State",
        ]);
    });
});

test("the editor opens unformatted and fills every wrapped line to the last character that fits", async ({
    page,
}) => {
    await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.restore({
            title: "A title with spaces - and hyphens",
            group_by: ["State", "City"],
            filter: [["State", "in", ["New York", "North Carolina"]]],
        });
    });

    await expect(
        page.locator("perspective-viewer #debug-panel-formatted"),
    ).toHaveAttribute("aria-pressed", "false");

    await expect(
        page.locator("perspective-viewer #debug-panel-editor #editor"),
    ).toHaveClass(/wordwrap/);

    const lines = await page.evaluate(() => {
        const content = document
            .querySelector("perspective-viewer")!
            .shadowRoot!.querySelector("#debug-panel-editor #content")!;

        const walker = document.createTreeWalker(content, NodeFilter.SHOW_TEXT);
        const range = document.createRange();
        const lines: number[] = [];
        let top = -Infinity;
        for (let node = walker.nextNode(); node; node = walker.nextNode()) {
            for (let i = 0; i < (node as Text).length; i++) {
                range.setStart(node, i);
                range.setEnd(node, i + 1);
                const rect = range.getClientRects()[0];
                if (rect.top > top + 2) {
                    lines.push(0);
                    top = rect.top;
                }

                lines[lines.length - 1] += 1;
            }
        }

        return lines;
    });

    expect(lines.length).toBeGreaterThan(2);
    const full = lines.slice(0, -1);
    expect(new Set(full).size).toBe(1);
    expect(lines.at(-1)).toBeLessThanOrEqual(full[0]);
});

test("the editor follows a title, theme and active panel change", async ({
    page,
}) => {
    const textarea = page.locator(
        "perspective-viewer #debug-panel-editor textarea",
    );

    const shown = async () => JSON.parse(await textarea.inputValue());
    await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        await viewer.resetThemes(["Pro Light", "Pro Dark"]);
        await viewer.restore({ title: "First", theme: "Pro Dark" });
    });

    await expect
        .poll(async () => {
            const config = await shown();
            return [config.title, config.theme];
        })
        .toEqual(["First", "Pro Dark"]);

    const ids = await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        const first = viewer.getPanelNames()[0];
        await viewer.addPanel({
            table: "load-viewer-csv",
            plugin: "Debug",
            title: "Second",
        });

        const second = viewer.getPanelNames().find((x) => x !== first);
        return { first, second };
    });

    for (const [id, title] of [
        [ids.second, "Second"],
        [ids.first, "First"],
    ]) {
        await page.evaluate((id) => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            viewer.setActivePanel(id);
        }, id);

        await expect.poll(async () => (await shown()).title).toBe(title);
    }
});
