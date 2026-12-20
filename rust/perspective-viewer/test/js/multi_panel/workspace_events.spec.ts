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

const EVENTS = [
    "perspective-panel-update",
    "perspective-config-update",
    "perspective-layout-update",
    "perspective-workspace-update",
];

test.beforeEach(async ({ page }) => {
    await page.goto("/rust/perspective-viewer/test/html/superstore.html");
    await page.evaluate(async () => {
        while (!window["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });
});

armInvariants(test);

async function restoreSplit(page, layout) {
    await page.evaluate(
        async ({ table, layout }) => {
            // @ts-ignore
            await document
                .querySelector("perspective-viewer")!
                .restoreWorkspace({
                    layout,
                    panels: { a: { table }, b: { table } },
                });
        },
        { table: TABLE, layout },
    );

    await drain(page);
}

async function record(page) {
    await page.evaluate((types) => {
        const viewer = document.querySelector("perspective-viewer")!;
        const log: { type: string; detail: any; saved?: any }[] = [];
        window["__EVENT_LOG__"] = log;
        for (const type of types) {
            viewer.addEventListener(type, (e: Event) => {
                const entry = { type, detail: (e as CustomEvent).detail };
                log.push(entry);
                if (type === "perspective-layout-update") {
                    // @ts-ignore
                    viewer.saveWorkspace().then((saved) => {
                        entry["saved"] = saved.layout;
                    });
                }
            });
        }
    }, EVENTS);
}

async function drain(page) {
    await page.evaluate(async () => {
        // @ts-ignore
        await document.querySelector("perspective-viewer")!.flush();
        await new Promise((x) => setTimeout(x, 50));
    });
}

async function events(page, type: string) {
    return page.evaluate(
        (type) =>
            (window["__EVENT_LOG__"] ?? []).filter((e) => e.type === type),
        type,
    );
}

async function count(page, type: string): Promise<number> {
    return (await events(page, type)).length;
}

async function divider(page) {
    const a = await page
        .locator('perspective-viewer regular-layout-frame[name="a"]')
        .boundingBox();
    const b = await page
        .locator('perspective-viewer regular-layout-frame[name="b"]')
        .boundingBox();

    expect(a).not.toBeNull();
    expect(b).not.toBeNull();
    return { x: (a!.x + a!.width + b!.x) / 2, y: a!.y + a!.height / 2 };
}

test.describe("workspace events", () => {
    test("panel-update fires before config-update with the same detail", async ({
        page,
    }) => {
        await page.evaluate(() => {
            const viewer = document.querySelector("perspective-viewer")!;
            const log: string[] = [];
            const details: any[] = [];
            window["__ORDER__"] = log;
            for (const type of [
                "perspective-panel-update",
                "perspective-config-update",
            ]) {
                viewer.addEventListener(type, (e: Event) => {
                    log.push(type);
                    details.push((e as CustomEvent).detail);
                    window["__SAME__"] =
                        details.length === 2 && details[0] === details[1];
                    window["__GROUP_BY__"] = (
                        e as CustomEvent
                    ).detail.getConfig().group_by;
                });
            }
        });

        await page.evaluate(async () => {
            // @ts-ignore
            await document
                .querySelector("perspective-viewer")!
                .restore({ group_by: ["State"] });
        });

        await drain(page);
        expect(await page.evaluate(() => window["__ORDER__"])).toEqual([
            "perspective-panel-update",
            "perspective-config-update",
        ]);

        expect(await page.evaluate(() => window["__SAME__"])).toBe(true);
        expect(await page.evaluate(() => window["__GROUP_BY__"])).toEqual([
            "State",
        ]);
    });

    test("a panel config change fires workspace-update and no layout-update", async ({
        page,
    }) => {
        await record(page);
        await page.evaluate(async () => {
            // @ts-ignore
            await document
                .querySelector("perspective-viewer")!
                .restore({ group_by: ["Region"] });
        });

        await drain(page);
        expect(await count(page, "perspective-workspace-update")).toBe(1);
        expect(await count(page, "perspective-layout-update")).toBe(0);
    });

    test("removePanel fires one workspace-update", async ({ page }) => {
        await restoreSplit(page, {
            type: "tab-layout",
            tabs: ["a", "b"],
            selected: 0,
        });

        await record(page);
        await page.evaluate(async () => {
            // @ts-ignore
            await document
                .querySelector("perspective-viewer")!
                .removePanel("b");
        });

        await drain(page);
        expect(await count(page, "perspective-workspace-update")).toBe(1);
        expect(await count(page, "perspective-layout-update")).toBe(1);
    });

    test("a divider drag fires nothing while moving and one layout-update after it ends", async ({
        page,
    }) => {
        await restoreSplit(page, {
            type: "split-layout",
            orientation: "horizontal",
            sizes: [0.5, 0.5],
            children: [
                { type: "tab-layout", tabs: ["a"], selected: 0 },
                { type: "tab-layout", tabs: ["b"], selected: 0 },
            ],
        });

        await record(page);
        const from = await divider(page);
        await page.mouse.move(from.x, from.y);
        await page.mouse.down();
        await page.mouse.move(from.x - 100, from.y, { steps: 5 });
        await page.waitForTimeout(100);
        expect(await count(page, "perspective-layout-update")).toBe(0);
        expect(await count(page, "perspective-workspace-update")).toBe(0);

        await page.mouse.up();
        await drain(page);
        const updates = await events(page, "perspective-layout-update");
        expect(updates).toHaveLength(1);
        expect(updates[0].detail.panels).toEqual(["a", "b"]);
        expect(updates[0].saved.sizes[0]).toBeLessThan(0.5);
        expect(await count(page, "perspective-workspace-update")).toBe(1);
    });

    test("a click on a background tab fires one layout-update", async ({
        page,
    }) => {
        await restoreSplit(page, {
            type: "tab-layout",
            tabs: ["a", "b"],
            selected: 0,
        });

        await record(page);
        await page
            .locator('perspective-viewer perspective-viewer-tab[slot="tab-b"]')
            .click();

        await drain(page);
        const updates = await events(page, "perspective-layout-update");
        expect(updates).toHaveLength(1);
        expect(updates[0].saved.selected).toBe(1);
    });

    test("setActivePanel on the active panel fires nothing", async ({
        page,
    }) => {
        const active = await page.evaluate(() =>
            // @ts-ignore
            document.querySelector("perspective-viewer")!.getActivePanel(),
        );

        await record(page);
        await page.evaluate(async (id) => {
            // @ts-ignore
            await document
                .querySelector("perspective-viewer")!
                .setActivePanel(id);
        }, active);

        await drain(page);
        expect(await count(page, "perspective-workspace-update")).toBe(0);
    });

    test("workspace-update has fired by the time flush() resolves", async ({
        page,
    }) => {
        await record(page);
        const fired = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")!;
            // @ts-ignore
            viewer.restore({ split_by: ["Category"] });
            // @ts-ignore
            await viewer.flush();
            return (window["__EVENT_LOG__"] ?? []).filter(
                (e) => e.type === "perspective-workspace-update",
            ).length;
        });

        expect(fired).toBe(1);
    });
});
