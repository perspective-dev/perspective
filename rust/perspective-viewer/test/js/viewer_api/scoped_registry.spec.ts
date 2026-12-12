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

import { test, expect } from "@perspective-dev/test";

const PRIVATE_TAGS = [
    "regular-layout",
    "regular-layout-frame",
    "regular-layout-tab",
    "regular-table",
];

const PUBLIC_TAGS = [
    "perspective-viewer",
    "perspective-viewer-plugin",
    "perspective-viewer-tab",
    "perspective-viewer-datagrid",
    "perspective-viewer-datagrid-toolbar",
];

const SPLIT_CONFIG = {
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
        one: { table: "load-viewer-csv", title: "One", group_by: ["State"] },
        two: {
            table: "load-viewer-csv",
            title: "Two",
            columns: ["Sales", "Profit"],
        },
    },
};

async function ready(page: any, url: string) {
    await page.goto(url);
    await page.evaluate(async () => {
        while (!window["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });
}

async function defined(page: any, tags: string[]): Promise<string[]> {
    return await page.evaluate(
        (tags: string[]) =>
            tags.filter((tag) => customElements.get(tag) !== undefined),
        tags,
    );
}

test.describe("Scoped custom element registry", () => {
    test.skip(
        ({ browserName }) => browserName === "firefox",
        "Firefox has no scoped custom element registries",
    );

    test("A viewer defined in a scoped registry draws and splits by tab drag", async ({
        page,
    }) => {
        await ready(
            page,
            "/rust/perspective-viewer/test/html/scoped-registry.html",
        );

        expect(await defined(page, [...PRIVATE_TAGS, ...PUBLIC_TAGS])).toEqual(
            [],
        );

        const drawn = await page.evaluate(async (config) => {
            const viewer = window["__TEST_VIEWER__"];
            await viewer.restoreWorkspace(config);
            await viewer.flush();
            const plugin = viewer.querySelector(
                'perspective-viewer-datagrid[slot="one"]',
            );

            const table = plugin.shadowRoot.querySelector("regular-table");
            const tab = viewer
                .querySelector('perspective-viewer-tab[slot="tab-two"]')
                .getBoundingClientRect();

            const bounds = viewer.getBoundingClientRect();
            return {
                panels: viewer.getPanelNames(),
                table: typeof table.draw,
                cell: table.querySelector("tbody td").textContent,
                from: {
                    x: tab.left + tab.width / 2,
                    y: tab.top + tab.height / 2,
                },
                to: {
                    x: bounds.left + bounds.width / 2,
                    y: bounds.bottom - 20,
                },
            };
        }, SPLIT_CONFIG);

        expect(drawn.panels).toEqual(["one", "two"]);
        expect(drawn.table).toBe("function");
        expect(drawn.cell).not.toBe("");
        await page.mouse.move(drawn.from.x, drawn.from.y);
        await page.mouse.down();
        await page.mouse.move(drawn.to.x, drawn.to.y, { steps: 10 });
        await page.mouse.up();
        await expect
            .poll(() =>
                page.evaluate(
                    () =>
                        window["__TEST_VIEWER__"].shadowRoot
                            .querySelector("regular-layout")
                            .save().orientation,
                ),
            )
            .toBe("vertical");
    });

    test("A later copy of the bundle defines into a scoped registry", async ({
        page,
    }) => {
        await ready(
            page,
            "/rust/perspective-viewer/test/html/superstore-all.html",
        );

        const result = await page.evaluate(
            async ([viewer_url, datagrid_url]) => {
                const viewer = await import(viewer_url);
                const datagrid = await import(datagrid_url);
                const registry = new CustomElementRegistry();
                viewer.defineCustomElements(registry);
                datagrid.defineCustomElements(registry);
                await registry.whenDefined("perspective-viewer");
                await registry.whenDefined("perspective-viewer-datagrid");
                const cls = registry.get("perspective-viewer") as any;
                await cls.registerPlugin(
                    "perspective-viewer-datagrid",
                    registry,
                );
                return {
                    shared: cls === customElements.get("perspective-viewer"),
                    datagrid:
                        registry.get("perspective-viewer-datagrid") !==
                        customElements.get("perspective-viewer-datagrid"),
                };
            },
            [
                "/node_modules/@perspective-dev/viewer/dist/cdn/perspective-viewer.js?copy",
                "/node_modules/@perspective-dev/viewer-datagrid/dist/cdn/perspective-viewer-datagrid.js?copy",
            ],
        );

        expect(result).toEqual({ shared: true, datagrid: true });
    });

    test("The default build keeps its layout and table elements out of the global registry", async ({
        page,
    }) => {
        await ready(
            page,
            "/rust/perspective-viewer/test/html/superstore-all.html",
        );

        expect(await defined(page, PRIVATE_TAGS)).toEqual([]);
        expect(await defined(page, PUBLIC_TAGS)).toEqual(PUBLIC_TAGS);
    });
});
