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

import {
    test,
    expect,
    compareContentsToSnapshot,
    API_VERSION,
    getShadowContents,
} from "../helpers.ts";

const get_contents = getShadowContents;

test.beforeEach(async ({ page }) => {
    await page.goto("/rust/perspective-viewer/test/html/superstore.html");
    await page.evaluate(async () => {
        while (!window["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });

    await page.evaluate(async () => {
        await document.querySelector("perspective-viewer")!.restore({
            plugin: "Debug",
        });
    });
});

test.describe("Events", () => {
    test("config-update event > fires on restore", async ({ page }) => {
        const config = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer");

            if (!viewer) {
                throw new Error("Viewer not found");
            }
            // @ts-ignore
            await viewer.getTable();
            let config;
            viewer.addEventListener("perspective-config-update", (event) => {
                // @ts-ignore
                config = event.detail.getConfig();
            });

            // @ts-ignore
            await viewer.restore({
                settings: true,
                group_by: ["State"],
                columns: ["Profit", "Sales"],
            });

            // @ts-ignore
            await viewer.flush();
            return config;
        });

        expect(config).toEqual({
            version: API_VERSION,
            aggregates: {},
            split_by: [],
            columns: ["Profit", "Sales"],
            columns_config: {},
            expressions: {},
            filter: [],
            plugin: "Debug",
            plugin_config: {},
            group_by: ["State"],
            group_rollup_mode: "rollup",
            split_rollup_mode: "flat",
            settings: true,
            sort: [],
            table: "load-viewer-csv",
            title: null,
        });

        const contents = await get_contents(page);

        await compareContentsToSnapshot(contents);
    });

    test("config-update event > fires on title edit", async ({ page }) => {
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer");
            window["acc"] = [];
            await viewer!.restore({
                settings: true,
            });

            viewer!.addEventListener("perspective-config-update", (event) => {
                window["acc"].push(event.detail.getConfig());
            });
        });

        const tab = page.locator("perspective-viewer perspective-viewer-tab");
        await tab.dblclick();
        const titleInput = tab.locator("input");
        await titleInput.focus();
        await titleInput.pressSequentially("New Title");
        await titleInput.blur();

        const result = await page.evaluate(async () => {
            return window["acc"];
        });

        expect(result.map((x) => x.title)).toEqual(["New Title"]);

        const config = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer");
            return await viewer?.save();
        });

        expect(config.title).toEqual("New Title");
    });
});

test.describe("Events (plugin switch)", () => {
    test.beforeEach(async ({ page }) => {
        await page.goto(
            "/rust/perspective-viewer/test/html/superstore-debug.html",
        );
        await page.evaluate(async () => {
            while (!window["__TEST_PERSPECTIVE_READY__"]) {
                await new Promise((x) => setTimeout(x, 10));
            }
        });
        await page.evaluate(async () => {
            await document.querySelector("perspective-viewer")!.restore({
                plugin: "Debug Styled",
            });
        });
    });

    test("config-update detail carries the committed plugin on a plugin+theme switch", async ({
        page,
    }) => {
        const seen = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")!;
            await viewer.getTable();
            await viewer.resetThemes(["Pro Light", "Pro Dark"]);
            const acc: Array<{ plugin: string; theme: string }> = [];
            viewer.addEventListener("perspective-config-update", (e) => {
                const detail = (e as CustomEvent).detail.getConfig();
                acc.push({ plugin: detail.plugin, theme: detail.theme });
            });

            await viewer.restore({ plugin: "Debug Alt", theme: "Pro Dark" });
            await viewer.flush();
            return acc;
        });

        expect(seen.length).toBeGreaterThan(0);
        for (const d of seen) {
            if (d.theme === "Pro Dark") {
                expect(d.plugin).toBe("Debug Alt");
            }
        }
        expect(seen[seen.length - 1].plugin).toBe("Debug Alt");
    });
});
