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

import { test, expect, PageView } from "@perspective-dev/test";
import {
    ACTIVE_DRAG,
    localDrag,
    shadowDragOver,
} from "../dragdrop/dragdrop_test_utils";

const ACTIVE_COLUMN = "#active-columns .column-selector-column";
const PIVOT_DRAG = ".pivot-column-draggable";

async function load(page, name: string) {
    await page.goto(`/rust/perspective-viewer/test/html/${name}`);
    await page.evaluate(async () => {
        while (!(window as any)["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });
}

test.beforeEach(async ({ page }) => {
    await load(page, "column-settings-enabled.html");
});

async function shiftDrag(page, source, target) {
    await page.keyboard.down("Shift");
    await localDrag(page, source, target);
    await page.keyboard.up("Shift");
}

async function recordActiveLayout(view: PageView) {
    await view.container.evaluate((viewer) => {
        const list = viewer.shadowRoot!.querySelector("#active-columns")!;
        const states: string[] = [];
        const record = () => {
            const rows = list.querySelectorAll(".column-selector-column");
            const state = JSON.stringify(
                Array.from(rows, (row) => {
                    const box = row.getBoundingClientRect();
                    return [
                        row.getAttribute("data-label"),
                        box.height,
                        box.top,
                    ];
                }),
            );

            if (states[states.length - 1] !== state) {
                states.push(state);
            }
        };

        new MutationObserver(record).observe(list, {
            subtree: true,
            childList: true,
            attributes: true,
        });

        const frame = () => {
            record();
            requestAnimationFrame(frame);
        };

        frame();
        (window as any).__ACTIVE_LAYOUT__ = states;
    });
}

async function activeLayoutStates(view: PageView): Promise<any[][][]> {
    return await view.container.evaluate(async (viewer: any) => {
        await viewer.flush();
        await new Promise((x) => requestAnimationFrame(x));
        await new Promise((x) => requestAnimationFrame(x));
        return (window as any).__ACTIVE_LAYOUT__.map((x: string) =>
            JSON.parse(x),
        );
    });
}

test.describe("Duplicate columns", () => {
    test("Shift+drag from Group By to Sort keeps the pivot", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            group_by: ["Region"],
            columns: ["Sales"],
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        const source = view.container.locator(`#group_by ${PIVOT_DRAG}`);
        await shiftDrag(page, source, view.container.locator("#sort"));
        await configUpdated();
        const config = await view.save();
        expect(config.group_by).toEqual(["Region"]);
        expect(config.sort).toEqual([["Region", "asc"]]);
    });

    test("Shift pressed during a drag from Group By to Sort keeps the pivot", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            group_by: ["Region"],
            columns: ["Sales"],
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        const source = view.container.locator(`#group_by ${PIVOT_DRAG}`);
        const target = view.container.locator("#sort");
        await shadowDragOver(page, source, target);
        await page.keyboard.down("Shift");
        const box = (await target.boundingBox())!;
        await page.mouse.move(
            box.x + box.width / 2 + 2,
            box.y + box.height / 2,
            { steps: 2 },
        );

        await page.mouse.up();
        await page.keyboard.up("Shift");
        await configUpdated();
        const config = await view.save();
        expect(config.group_by).toEqual(["Region"]);
        expect(config.sort).toEqual([["Region", "asc"]]);
    });

    test("a plain drag from Group By to Sort moves the pivot", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            group_by: ["Region"],
            columns: ["Sales"],
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        const source = view.container.locator(`#group_by ${PIVOT_DRAG}`);
        await localDrag(page, source, view.container.locator("#sort"));
        await configUpdated();
        const config = await view.save();
        expect(config.group_by).toEqual([]);
        expect(config.sort).toEqual([["Region", "asc"]]);
    });

    test("Shift+drag within the active columns adds a duplicate", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            columns: ["Sales", "Profit"],
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        const source = view.container.locator(ACTIVE_DRAG).first();
        const target = view.container.locator(ACTIVE_COLUMN).nth(1);
        await shiftDrag(page, source, target);
        await configUpdated();
        const config = await view.save();
        expect(config.columns).toEqual(["Sales", "Sales 1", "Profit"]);
        expect(config.expressions).toEqual({ "Sales 1": '"Sales"' });
    });

    test("a plain drag within the active columns moves the column", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            columns: ["Sales", "Profit", "Quantity"],
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        const source = view.container.locator(ACTIVE_DRAG).first();
        const target = view.container.locator(ACTIVE_COLUMN).nth(2);
        await localDrag(page, source, target);
        await configUpdated();
        const config = await view.save();
        expect(config.columns).toEqual(["Profit", "Quantity", "Sales"]);
        expect(config.expressions).toEqual({});
    });

    test("the active column menu duplicates a column with its aggregate", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            group_by: ["Region"],
            columns: ["Sales", "Profit"],
            aggregates: { Sales: "mean" },
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        await view.container
            .locator(ACTIVE_COLUMN)
            .first()
            .click({ button: "right", position: { x: 10, y: 10 } });

        const menu = page.locator("perspective-context-menu");
        await menu.waitFor();
        await menu
            .locator(".context-menu-item", { hasText: "Duplicate" })
            .click();

        await configUpdated();
        const config = await view.save();
        expect(config.columns).toEqual(["Sales", "Sales 1", "Profit"]);
        expect(config.expressions).toEqual({ "Sales 1": '"Sales"' });
        expect(config.aggregates).toEqual({
            Sales: "mean",
            "Sales 1": "mean",
        });
    });

    test("duplicating a duplicate takes the next free number", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            columns: ["Sales", "Sales 1", "Sales 3", "Profit"],
            expressions: { "Sales 1": '"Sales"', "Sales 3": '"Sales"' },
        });

        for (const [index, columns] of [
            [1, ["Sales", "Sales 1", "Sales 2", "Sales 3", "Profit"]],
            [
                2,
                ["Sales", "Sales 1", "Sales 2", "Sales 4", "Sales 3", "Profit"],
            ],
        ] as [number, string[]][]) {
            const configUpdated = await view.getEventListener(
                "perspective-config-update",
            );

            await view.container
                .locator(ACTIVE_COLUMN)
                .nth(index)
                .click({ button: "right", position: { x: 10, y: 10 } });

            await page
                .locator("perspective-context-menu .context-menu-item", {
                    hasText: "Duplicate",
                })
                .click();

            await configUpdated();
            expect((await view.save()).columns).toEqual(columns);
        }
    });

    test("duplicating a column reuses its unused duplicate", async ({
        page,
    }) => {
        const view = new PageView(page);
        const expressions = { "Sales 1": '"Profit"', "Sales 2": '"Sales"' };
        await view.restore({
            settings: true,
            columns: ["Sales", "Profit"],
            expressions,
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        await view.container
            .locator(ACTIVE_COLUMN)
            .first()
            .click({ button: "right", position: { x: 10, y: 10 } });

        await page
            .locator("perspective-context-menu .context-menu-item", {
                hasText: "Duplicate",
            })
            .click();

        await configUpdated();
        const config = await view.save();
        expect(config.columns).toEqual(["Sales", "Sales 2", "Profit"]);
        expect(config.expressions).toEqual(expressions);
    });

    test("duplicating an expression column copies its expression", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            columns: ["Double"],
            expressions: { Double: '"Sales" * 2' },
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        await view.container
            .locator(ACTIVE_COLUMN)
            .first()
            .click({ button: "right", position: { x: 10, y: 10 } });

        await page
            .locator("perspective-context-menu .context-menu-item", {
                hasText: "Duplicate",
            })
            .click();

        await configUpdated();
        const config = await view.save();
        expect(config.columns).toEqual(["Double", "Double 1"]);
        expect(config.expressions).toEqual({
            Double: '"Sales" * 2',
            "Double 1": '"Sales" * 2',
        });
    });

    test("a Shift+drag drop onto the labelled slot never moves a row", async ({
        page,
    }) => {
        await load(page, "superstore-debug.html");
        const view = new PageView(page);
        await view.restore({
            settings: true,
            columns: ["Sales", "Profit", "Quantity"],
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        const source = view.container.locator(ACTIVE_DRAG).nth(1);
        const target = view.container.locator(ACTIVE_COLUMN).first();
        await page.keyboard.down("Shift");
        await shadowDragOver(page, source, target);
        await recordActiveLayout(view);
        await page.mouse.up();
        await page.keyboard.up("Shift");
        await configUpdated();
        const states = await activeLayoutStates(view);
        const config = await view.save();
        expect(config.columns).toEqual([
            "Profit 1",
            "Sales",
            "Profit",
            "Quantity",
        ]);

        const settled = states[states.length - 1];
        expect(settled[0][0]).toEqual("Columns");
        for (const state of states) {
            expect(state).toEqual(settled.slice(0, state.length));
        }
    });

    test("the active column menu's Duplicate never moves a row", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            columns: ["Sales", "Profit", "Quantity"],
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        await view.container
            .locator(ACTIVE_COLUMN)
            .first()
            .click({ button: "right", position: { x: 10, y: 10 } });

        const menu = page.locator("perspective-context-menu");
        await menu.waitFor();
        await recordActiveLayout(view);
        await menu
            .locator(".context-menu-item", { hasText: "Duplicate" })
            .click();

        await configUpdated();
        const states = await activeLayoutStates(view);
        const settled = states[states.length - 1];
        expect(settled).toHaveLength(states[0].length + 1);
        for (const state of states) {
            expect(state).toEqual(settled.slice(0, state.length));
        }
    });

    test("typing a sorted column into Sort adds a second entry", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            columns: ["Sales"],
            sort: [["Sales", "desc"]],
        });

        const configUpdated = await view.getEventListener(
            "perspective-config-update",
        );

        const input = view.container.locator("#sort .column-empty-input");
        await input.fill("Sales");
        await input.press("Enter");
        await configUpdated();
        const config = await view.save();
        expect(config.sort).toEqual([
            ["Sales", "desc"],
            ["Sales", "asc"],
        ]);
    });

    test("typing a grouped column into Group By adds nothing", async ({
        page,
    }) => {
        const view = new PageView(page);
        await view.restore({
            settings: true,
            group_by: ["Region"],
            columns: ["Sales"],
        });

        const input = view.container.locator("#group_by .column-empty-input");
        await input.fill("Region");
        await input.press("Enter");
        const config = await view.save();
        expect(config.group_by).toEqual(["Region"]);
    });
});
