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
import { TABLE, ready, saveWorkspace } from "./helpers.ts";

const SHARED = "t";

function warnings(page: Page, pattern: RegExp): string[] {
    const out: string[] = [];
    page.on("console", (msg) => {
        if (msg.type() === "warning" && pattern.test(msg.text())) {
            out.push(msg.text());
        }
    });

    return out;
}

async function twoWorkers(page: Page) {
    await page.evaluate(async (name) => {
        const { default: perspective } =
            await import("/node_modules/@perspective-dev/client/dist/cdn/perspective.js");

        const viewer = document.querySelector("perspective-viewer")! as any;
        const csvs = { w1: "a\n1", w2: "a\n2\n3" };
        for (const [client, csv] of Object.entries(csvs)) {
            const worker = await perspective.worker(undefined, {
                name: client,
            });

            await worker.table(csv, { name });
            await viewer.load(worker);
        }
    }, SHARED);
}

async function addPanel(page: Page, config: any): Promise<string> {
    return await page.evaluate(async (config) => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        const id = await viewer.addPanel(config);
        await viewer.flush();
        return id;
    }, config);
}

async function save(page: Page, panel?: string): Promise<any> {
    return await page.evaluate(async (panel) => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        return await viewer.save(panel ? { panel } : undefined);
    }, panel);
}

async function size(page: Page, panel: string): Promise<number> {
    return await page.evaluate(async (panel) => {
        const viewer = document.querySelector("perspective-viewer")! as any;
        const table = await viewer.getTable({ panel });
        return await table.size();
    }, panel);
}

test.beforeEach(async ({ page }) => {
    await ready({ page });
});

test.describe("Panel `client` field", () => {
    test("save() omits `client` with one client", async ({ page }) => {
        expect((await save(page)).client).toBeUndefined();
        const config = await saveWorkspace(page);
        for (const panel of Object.values(config.panels) as any[]) {
            expect(panel.client).toBeUndefined();
        }
    });

    test("an ambiguous table saves and binds its own `client`", async ({
        page,
    }) => {
        await twoWorkers(page);
        const first = await addPanel(page, { table: SHARED, client: "w1" });
        const second = await addPanel(page, { table: SHARED, client: "w2" });
        expect(await size(page, first)).toBe(1);
        expect(await size(page, second)).toBe(2);
        await expect
            .poll(async () => (await save(page, first)).client)
            .toBe("w1");
        expect((await save(page, second)).client).toBe("w2");
        const config = await saveWorkspace(page);
        expect(config.panels[first].client).toBe("w1");
        expect(config.panels[second].client).toBe("w2");
        const unique = Object.values(config.panels).filter(
            (x: any) => x.table === TABLE,
        );

        expect(unique.length).toBeGreaterThan(0);
        for (const panel of unique as any[]) {
            expect(panel.client).toBeUndefined();
        }
    });

    test("a workspace round trip keeps each panel and derivation on its client", async ({
        page,
    }) => {
        await twoWorkers(page);
        const first = await addPanel(page, { table: SHARED, client: "w1" });
        const second = await addPanel(page, { table: SHARED, client: "w2" });
        await page.evaluate(async (panel) => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            await viewer.restore(
                { table: { table: "t", group_by: ["a"] }, client: "w2" },
                { panel },
            );
        }, second);

        const saved = await saveWorkspace(page);
        const derived = Object.values(saved.derived_tables) as any[];
        expect(derived).toHaveLength(1);
        expect(derived[0].client).toBe("w2");
        await page.evaluate(async (config) => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            await viewer.restoreWorkspace(config);
            await viewer.flush();
        }, saved);

        expect(await size(page, first)).toBe(1);
        expect(await saveWorkspace(page)).toEqual(saved);
    });

    test("an unknown `client` with one client loaded warns and binds it", async ({
        page,
    }) => {
        const warned = warnings(page, /`client` "nope" is not loaded/);
        const id = await addPanel(page, { table: TABLE, client: "nope" });
        expect(await size(page, id)).toBeGreaterThan(0);
        expect((await save(page, id)).client).toBeUndefined();
        expect(warned.length).toBeGreaterThan(0);
    });

    test("an ambiguous table without `client` warns and binds the first host", async ({
        page,
    }) => {
        await twoWorkers(page);
        const warned = warnings(page, /"t" is hosted by clients "w1", "w2"/);
        const id = await addPanel(page, { table: SHARED });
        expect(await size(page, id)).toBe(1);
        expect(warned.length).toBeGreaterThan(0);
    });

    test("a `client` without `table` warns and is ignored", async ({
        page,
    }) => {
        const warned = warnings(page, /`client` "w2" has no `table`/);
        const before = await save(page);
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            await viewer.restore({ client: "w2" });
        });

        expect(await save(page)).toEqual(before);
        expect(warned).toHaveLength(1);
    });
});
