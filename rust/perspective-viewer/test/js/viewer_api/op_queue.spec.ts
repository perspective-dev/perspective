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

const TABLE = "load-viewer-csv";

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

async function loadRecorderPlugin(page) {
    await page.evaluate(async (table) => {
        const g = window as any;
        g.__DRAWN__ = new Set();
        g.__DRAWS__ = 0;
        const BasePlugin = customElements.get("perspective-viewer-plugin")!;
        class RecorderPlugin extends BasePlugin {
            get_static_config() {
                return {
                    name: "Recorder",
                    priority: 100,
                    select_mode: "select",
                    config_column_names: [],
                    group_rollup_modes: ["rollup", "flat", "total"],
                    split_rollup_modes: ["flat", "rollup"],
                };
            }

            async draw() {
                g.__DRAWS__++;
                g.__DRAWN__.add(this.getAttribute("slot"));
            }
        }

        customElements.define("recorder-plugin", RecorderPlugin);
        (customElements.get("perspective-viewer") as any).registerPlugin(
            "recorder-plugin",
        );

        class FlatPlugin extends BasePlugin {
            get_static_config() {
                return {
                    name: "Flat",
                    select_mode: "select",
                    min_config_columns: 2,
                    config_column_names: ["X", "Y"],
                    group_rollup_modes: ["flat"],
                    split_rollup_modes: ["flat"],
                };
            }

            async draw() {}
        }

        customElements.define("flat-plugin", FlatPlugin);
        (customElements.get("perspective-viewer") as any).registerPlugin(
            "flat-plugin",
        );

        const old = document.querySelector("perspective-viewer") as any;
        await old.delete();
        old.remove();
        const viewer = document.createElement("perspective-viewer") as any;
        document.body.append(viewer);
        await viewer.load(g.__TEST_WORKER__);
        await viewer.restore({ table, plugin: "Recorder" });
        await viewer.flush();
    }, TABLE);
}

test.describe("op queue", () => {
    test("unawaited restores land in call order", async ({ page }) => {
        const config = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const first = viewer.restore({ group_by: ["State"] });
            const second = viewer.restore({ split_by: ["Category"] });
            const third = viewer.restore({ group_by: ["Region"] });
            await Promise.all([first, second, third]);
            return await viewer.save();
        });

        expect(config.group_by).toEqual(["Region"]);
        expect(config.split_by).toEqual(["Category"]);
    });

    test("a restore covered by a later one resolves with it", async ({
        page,
    }) => {
        const result = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const first = viewer.restore({ group_by: ["State"] });
            const second = viewer.restore({
                group_by: ["Region"],
                sort: [["Sales", "desc"]],
            });

            const settled = await Promise.allSettled([first, second]);
            const config = await viewer.save();
            return {
                statuses: settled.map((x) => x.status),
                group_by: config.group_by,
                sort: config.sort,
            };
        });

        expect(result.statuses).toEqual(["fulfilled", "fulfilled"]);
        expect(result.group_by).toEqual(["Region"]);
        expect(result.sort).toEqual([["Sales", "desc"]]);
    });

    test("only the invalid one of two unawaited restores rejects", async ({
        page,
    }) => {
        const result = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const first = viewer.restore(
                { group_by: ["State"] },
                { suppress_errors: true },
            );

            const second = viewer.restore(
                { group_by: ["Not A Column"] },
                { suppress_errors: true },
            );

            const settled = await Promise.allSettled([first, second]);
            const after = await viewer.save();
            return {
                statuses: settled.map((x) => x.status),
                group_by: after.group_by,
            };
        });

        expect(result.statuses).toEqual(["fulfilled", "rejected"]);
        expect(result.group_by).toEqual(["State"]);
    });

    test("restores with partially overlapping fields both apply", async ({
        page,
    }) => {
        const config = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const first = viewer.restore({
                group_by: ["State"],
                sort: [["Sales", "desc"]],
            });

            const second = viewer.restore({
                group_by: ["Region"],
                split_by: ["Category"],
            });

            await Promise.all([first, second]);
            return await viewer.save();
        });

        expect(config.group_by).toEqual(["Region"]);
        expect(config.split_by).toEqual(["Category"]);
        expect(config.sort).toEqual([["Sales", "desc"]]);
    });

    test("a restore made during a slow load applies after it", async ({
        page,
    }) => {
        const result = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const table = await viewer.getTable();
            let release: (x: unknown) => void = () => {};
            const slow = new Promise((resolve) => {
                release = resolve;
            });

            const order: string[] = [];
            const load = viewer.load(slow).then(() => order.push("load"));
            const restore = viewer
                .restore({ group_by: ["State"] })
                .then(() => order.push("restore"));

            await new Promise((x) => setTimeout(x, 50));
            const pending = order.length;
            release(table);
            await Promise.all([load, restore]);
            const config = await viewer.save();
            return { pending, order, group_by: config.group_by };
        });

        expect(result.pending).toBe(0);
        expect(result.order).toEqual(["load", "restore"]);
        expect(result.group_by).toEqual(["State"]);
    });

    test("a later load supersedes an earlier one that has not resolved", async ({
        page,
    }) => {
        const result = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const table = await viewer.getTable();
            let release: (x: unknown) => void = () => {};
            const slow = new Promise((resolve) => {
                release = resolve;
            });

            const first = viewer.load(slow);
            const second = viewer.load(table);
            release(table);
            const settled = await Promise.allSettled([first, second]);
            const loaded = await viewer.getTable();
            return {
                statuses: settled.map((x) => x.status),
                same: (await loaded.get_name()) === (await table.get_name()),
            };
        });

        expect(result.statuses).toEqual(["fulfilled", "fulfilled"]);
        expect(result.same).toBe(true);
    });

    test("every commit a restore or load makes is described before it renders", async ({
        page,
    }) => {
        const warnings: string[] = [];
        page.on("console", (msg) => {
            if (msg.text().includes("was not described")) {
                warnings.push(msg.text());
            }
        });

        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const table = await viewer.getTable();
            await viewer.restore({
                group_by: ["State"],
                columns: ["Sales", "x"],
                expressions: { x: '"Sales" * 2' },
            });

            await viewer.restore({ plugin: "Debug", split_by: ["Category"] });
            await viewer.load(table);
            await viewer.restore({ group_by: ["Region"] });
            await viewer.flush();
        });

        expect(warnings).toEqual([]);
    });

    test("the busy indicator is on while an op is queued and off once it settles", async ({
        page,
    }) => {
        const indicator = page.locator(
            "perspective-viewer span#status_updating",
        );
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            await viewer.restore({ settings: true });
            const table = await viewer.getTable();
            const slow = new Promise((resolve) => {
                (window as any).__RELEASE__ = () => resolve(table);
            });

            (window as any).__LOAD__ = viewer.load(slow);
        });

        await expect(indicator).toHaveClass(/updating/);
        await page.evaluate(async () => {
            (window as any).__RELEASE__();
            await (window as any).__LOAD__;
            await (
                document.querySelector("perspective-viewer")! as any
            ).flush();
        });

        await expect(indicator).not.toHaveClass(/updating/);
    });

    test("unawaited workspace and panel restores land in call order", async ({
        page,
    }) => {
        const result = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const { panels } = await viewer.saveWorkspace();
            const [config] = Object.values(panels) as any[];
            const settled = await Promise.allSettled([
                viewer.restore({ group_by: ["State"] }),
                viewer.restoreWorkspace({ panels: { x: config, y: config } }),
                viewer.restore({ group_by: ["Region"] }, { panel: "x" }),
                viewer.restoreWorkspace({ masters: ["y"] }),
                viewer.restore({ split_by: ["Category"] }, { panel: "x" }),
            ]);

            const x = await viewer.save({ panel: "x" });
            return {
                statuses: settled.map((x) => x.status),
                panels: viewer.getPanelNames().sort(),
                group_by: x.group_by,
                split_by: x.split_by,
            };
        });

        expect(result).toEqual({
            statuses: Array(5).fill("fulfilled"),
            panels: ["x", "y"],
            group_by: ["Region"],
            split_by: ["Category"],
        });
    });

    test("a later restoreWorkspace replaces unawaited earlier calls, which resolve", async ({
        page,
    }) => {
        const result = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const { panels } = await viewer.saveWorkspace();
            const [config] = Object.values(panels) as any[];
            const settled = await Promise.allSettled([
                viewer.restoreWorkspace({ panels: { x: config } }),
                viewer.restoreWorkspace({ unknown: true }),
                viewer.restore({ group_by: ["State"] }, { panel: "x" }),
                viewer.restoreWorkspace({ panels: { z: config } }),
            ]);

            return {
                statuses: settled.map((x) => x.status),
                panels: viewer.getPanelNames(),
            };
        });

        expect(result).toEqual({
            statuses: ["fulfilled", "rejected", "fulfilled", "fulfilled"],
            panels: ["z"],
        });
    });

    const GOOD = { table: TABLE };
    const MISSING = { table: "missing" };
    const ONLY_Y = { layout: { type: "tab-layout", tabs: ["y"] } };
    const CYCLE = {
        derived_tables: { a: { table: "b" }, b: { table: "a" } },
    };

    for (const [name, calls, statuses, panels] of [
        [
            "invalid configs",
            [
                [{ panels: { x: GOOD } }],
                [ONLY_Y],
                [{ panels: {}, ...CYCLE }],
                [{ palette: { a: "red" } }],
                [{ masters: ["x"] }],
            ],
            ["fulfilled", "rejected", "rejected", "rejected", "fulfilled"],
            ["x"],
        ],
        [
            "a layout which drops a restored panel",
            [
                [{ panels: { x: GOOD, y: GOOD } }],
                [{ group_by: ["State"] }, "x"],
                [ONLY_Y],
            ],
            ["fulfilled", "fulfilled", "fulfilled"],
            ["y"],
        ],
        [
            "a panel its own layout does not place",
            [
                [{ panels: { x: GOOD, y: GOOD }, ...ONLY_Y }],
                [{ group_by: ["State"] }, "x"],
            ],
            ["fulfilled", "rejected"],
            ["y"],
        ],
        [
            "a missing table, then a panel with a valid one",
            [
                [{ panels: { x: MISSING } }],
                [{ masters: [] }],
                [GOOD, "x"],
                [{ panels: { x: MISSING } }],
                [GOOD, "x"],
            ],
            ["rejected", "fulfilled", "fulfilled", "rejected", "fulfilled"],
            ["x"],
        ],
        [
            "a replacement with a missing table",
            [[{ panels: { x: GOOD } }], [{ panels: { z: MISSING } }]],
            ["fulfilled", "rejected"],
            [],
        ],
    ] as [string, [object, string?][], string[], string[]][]) {
        test(`unawaited workspace calls have the same result as awaited ones: ${name}`, async ({
            page,
        }) => {
            const [awaited, unawaited] = await page.evaluate(
                async ({ calls, table }) => {
                    const viewer = document.querySelector(
                        "perspective-viewer",
                    )! as any;

                    const results = [];
                    for (const is_awaited of [true, false]) {
                        await viewer.restoreWorkspace({
                            panels: { start: { table } },
                        });

                        const settled = [];
                        for (const [update, panel] of calls) {
                            const call = panel
                                ? viewer.restore(update, { panel })
                                : viewer.restoreWorkspace(update);
                            settled.push(Promise.allSettled([call]));
                            if (is_awaited) {
                                await settled.at(-1);
                            }
                        }

                        const statuses = (await Promise.all(settled)).map(
                            ([x]) => x.status,
                        );

                        const saved = await viewer.saveWorkspace();
                        results.push({ statuses, saved });
                    }

                    return results;
                },
                { calls, table: TABLE },
            );

            expect(unawaited).toEqual(awaited);
            expect(unawaited.statuses).toEqual(statuses);
            expect(Object.keys(unawaited.saved.panels)).toEqual(panels);
        });
    }

    test("unawaited workspace and panel restores draw only their merged result", async ({
        page,
    }) => {
        await loadRecorderPlugin(page);
        const result = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const { panels } = await viewer.saveWorkspace();
            const [config] = Object.values(panels) as any[];
            const drawn = (window as any).__DRAWN__;
            drawn.clear();
            await Promise.all([
                viewer.restoreWorkspace({ panels: { x: config } }),
                viewer.restore({ group_by: ["State"] }, { panel: "x" }),
                viewer.restoreWorkspace({ panels: { z: config } }),
                viewer.restore({ group_by: ["Region"] }, { panel: "z" }),
            ]);

            await viewer.flush();
            const { group_by } = await viewer.save({ panel: "z" });
            return { drawn: [...drawn], group_by };
        });

        expect(result).toEqual({ drawn: ["z"], group_by: ["Region"] });
    });

    for (const [name, payloads, configs, draws] of [
        ["a Table, then restores", ["table"], 3, 2],
        ["a Promise<Table>, then restores", ["promise"], 3, 2],
        ["a Promise<Client>, then restores", ["client"], 3, 1],
        ["a Table twice", ["table", "table"], 0, 1],
        ["a Promise<Table> twice", ["promise", "promise"], 0, 1],
        ["a Promise<Table> twice, then restores", ["promise", "promise"], 3, 2],
    ] as [string, string[], number, number][]) {
        test(`unawaited calls on an empty viewer draw only their merged result: ${name}`, async ({
            page,
        }) => {
            await loadRecorderPlugin(page);
            const result = await page.evaluate(
                async ({ payloads, configs, name }) => {
                    const g = window as any;
                    const table = await g.__TEST_WORKER__.open_table(name);
                    const promise = new Promise((resolve) =>
                        setTimeout(() => resolve(table), 50),
                    );

                    const sources = {
                        table,
                        promise,
                        client: Promise.resolve(g.__TEST_WORKER__),
                    };

                    const viewer = document.createElement(
                        "perspective-viewer",
                    ) as any;
                    document.body.append(viewer);
                    g.__DRAWS__ = 0;
                    const loads = payloads.map((x) => viewer.load(sources[x]));
                    const updates = [
                        payloads.includes("client") ? { table: name } : {},
                        { group_by: ["State"] },
                        { columns: ["Sales"] },
                    ].slice(0, configs);

                    const restores = updates.map((x) => viewer.restore(x));
                    await Promise.all([...loads, ...restores]);
                    await viewer.flush();
                    const { group_by, columns } = await viewer.save();
                    return { draws: g.__DRAWS__, group_by, columns };
                },
                { payloads, configs, name: TABLE },
            );

            expect(result.draws).toBe(draws);
            expect(result.group_by).toEqual(configs ? ["State"] : []);
            if (configs) {
                expect(result.columns).toEqual(["Sales"]);
            }
        });
    }

    for (const [name, update] of [
        ["a derived table", { table: { table: TABLE, group_by: ["State"] } }],
        ["the settings panel", { table: TABLE, settings: true }],
    ] as [string, object][]) {
        test(`unawaited restores after one which creates a panel apply after it: ${name}`, async ({
            page,
        }) => {
            await loadRecorderPlugin(page);
            const result = await page.evaluate(async (update) => {
                const g = window as any;
                const viewer = document.createElement(
                    "perspective-viewer",
                ) as any;
                document.body.append(viewer);
                viewer.load(g.__TEST_WORKER__);
                g.__DRAWS__ = 0;
                const settled = await Promise.allSettled([
                    viewer.restore(update),
                    viewer.restore({ title: "A" }),
                    viewer.restore({ columns: ["Sales"] }),
                ]);

                await viewer.flush();
                const { title, columns } = await viewer.save();
                return {
                    statuses: settled.map((x) => x.status),
                    draws: g.__DRAWS__,
                    title,
                    columns,
                };
            }, update);

            expect(result).toEqual({
                statuses: ["fulfilled", "fulfilled", "fulfilled"],
                draws: 1,
                title: "A",
                columns: ["Sales"],
            });
        });
    }

    test("a load after an unawaited restoreWorkspace applies after it", async ({
        page,
    }) => {
        const result = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const table = await viewer.getTable();
            await Promise.all([
                viewer.restoreWorkspace({ panels: null }),
                viewer.load(table),
            ]);

            return (await viewer.save()).table;
        });

        expect(result).toEqual(TABLE);
    });

    test("an invalid restore after an unawaited restoreWorkspace rejects alone", async ({
        page,
    }) => {
        const result = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer")! as any;
            const { panels } = await viewer.saveWorkspace();
            const [config] = Object.values(panels) as any[];
            const settled = await Promise.allSettled([
                viewer.restoreWorkspace({ panels: { x: config } }),
                viewer.restore({ group_by: ["State"] }, { panel: "x" }),
                viewer.restore({ group_by: ["Not A Column"] }, { panel: "x" }),
                viewer.restore({ split_by: ["Category"] }, { panel: "x" }),
            ]);

            const { group_by, split_by } = await viewer.save({ panel: "x" });
            return {
                statuses: settled.map((x) => x.status),
                group_by,
                split_by,
            };
        });

        expect(result).toEqual({
            statuses: ["fulfilled", "fulfilled", "rejected", "fulfilled"],
            group_by: ["State"],
            split_by: ["Category"],
        });
    });

    const GROUPED = { group_by: ["State"] };
    const FLAT = { plugin: "Flat" };
    const TOTAL = { group_rollup_mode: "total" };
    for (const [name, updates, expected] of [
        [
            "another table",
            [GROUPED, { table: "other" }],
            { table: "other", group_by: [] },
        ],
        ["a null table", [GROUPED, { table: null }], GROUPED],
        ["the same table", [GROUPED, { table: TABLE }], GROUPED],
        [
            "another table and back",
            [GROUPED, { table: "other" }, { table: TABLE }],
            { table: TABLE, group_by: [] },
        ],
        ["a total rollup", [GROUPED, TOTAL], { ...TOTAL, group_by: [] }],
        [
            "an unsupported total rollup",
            [FLAT, GROUPED, TOTAL],
            { ...GROUPED, group_rollup_mode: "flat" },
        ],
        [
            "a plugin which does not support an earlier total rollup",
            [TOTAL, FLAT],
            { ...FLAT, group_by: [], group_rollup_mode: "flat" },
        ],
        [
            "a plugin which supports an earlier unsupported rollup",
            [FLAT, { split_rollup_mode: "rollup" }, { plugin: "Recorder" }],
            { plugin: "Recorder", split_rollup_mode: "flat" },
        ],
        [
            "a plugin which needs more columns",
            [{ columns: ["State"] }, FLAT],
            FLAT,
        ],
        [
            "cleared and refilled column styles",
            [
                { columns_config: { Sales: { a: 1 } } },
                { columns_config: null },
                { columns_config: { Profit: { b: 2 } } },
            ],
            { columns_config: { Profit: { b: 2 } } },
        ],
    ] as [string, object[], object][]) {
        test(`unawaited restores have the same result as awaited ones: ${name}`, async ({
            page,
        }) => {
            await loadRecorderPlugin(page);
            const [awaited, unawaited] = await page.evaluate(
                async ({ updates, table }) => {
                    const viewer = document.querySelector(
                        "perspective-viewer",
                    )! as any;

                    const client = await viewer.getClient();
                    await client.table("a,b\n1,x\n2,y", { name: "other" });
                    const results = [];
                    for (const is_awaited of [true, false]) {
                        await viewer.reset(true);
                        await viewer.restore({
                            table,
                            plugin: "Recorder",
                            group_by: ["City"],
                        });

                        const calls = [];
                        for (const update of updates) {
                            calls.push(viewer.restore(update));
                            if (is_awaited) {
                                await calls.at(-1);
                            }
                        }

                        await Promise.all(calls);
                        results.push(await viewer.save());
                    }

                    return results;
                },
                { updates, table: TABLE },
            );

            expect(unawaited).toEqual(awaited);
            expect(unawaited).toMatchObject(expected);
        });
    }

    for (const [key, mode] of [
        ["group_rollup_mode", "total"],
        ["split_rollup_mode", "rollup"],
    ]) {
        test(`a ${key} the plugin does not support is dropped with a warning`, async ({
            page,
            consoleLogs,
        }) => {
            consoleLogs.expectedLogs.push(
                "warning",
                new RegExp(
                    `Dropping \`${key}\`: "${mode}" is not supported by plugin "Debug"`,
                ),
            );

            const [before, after] = await page.evaluate(
                async (update) => {
                    const viewer = document.querySelector(
                        "perspective-viewer",
                    )! as any;

                    await viewer.restore({
                        group_by: ["State"],
                        split_by: ["Category"],
                    });

                    const before = await viewer.save();
                    await viewer.restore(update);
                    return [before, await viewer.save()];
                },
                { [key]: mode },
            );

            expect(after).toEqual(before);
        });
    }
});
