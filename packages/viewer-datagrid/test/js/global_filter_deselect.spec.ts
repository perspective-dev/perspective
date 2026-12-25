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

// Removing a global filter from the `GlobalFilterBar` (chip ×)
// must also clear the ORIGINATING master panel's selection state — the
// datagrid's row-tree highlight otherwise outlives the filter it produced,
// implying a cross-filter that no longer exists. The host routes this
// through the plugin's optional `deselect()` method, which is SILENT (no
// selection events), so the removal cannot echo back into the filter set.

import { expect, test } from "@perspective-dev/test";
import type { Page } from "@playwright/test";

const TABLE = "load-viewer-csv";

/// Selection state of the master datagrid, read off its internal model.
async function master_selection(page: Page) {
    return await page.evaluate(() => {
        const plugin = document.querySelector("#master") as any;
        return {
            areas: plugin.model._selection_state.selected_areas.length,
            tree_id: plugin.model._tree_selection_id ?? null,
        };
    });
}

function wait_deselected(page: Page) {
    return page.waitForFunction(() => {
        const plugin = document.querySelector("#master") as any;
        return (
            plugin.model._selection_state.selected_areas.length === 0 &&
            plugin.model._tree_selection_id === undefined
        );
    });
}

/// Two datagrid panels — the seed (grouped, the master candidate) and a
/// flat detail — with the seed toggled to master via the context menu.
async function setup(
    page: Page,
    seed: Record<string, unknown> = {},
    edit_mode = "SELECT_ROW_TREE",
) {
    await page.goto("/tools/test/src/html/basic-test.html");
    await page.evaluate(async () => {
        while (!(window as any)["__TEST_PERSPECTIVE_READY__"]) {
            await new Promise((x) => setTimeout(x, 10));
        }
    });

    await page.evaluate(
        async ({ table, seed }) => {
            const viewer = document.querySelector("perspective-viewer") as any;
            await viewer.restore({
                plugin: "Datagrid",
                group_by: ["State"],
                columns: ["Sales"],
                ...seed,
            });
            document.querySelector("perspective-viewer-datagrid")!.id =
                "master";
            await viewer.addPanel({
                plugin: "Datagrid",
                table,
                columns: ["State", "Sales"],
            });
            // The `GlobalFilterBar` chips live in the status bar, whose
            // whole body renders only while the settings panel is open.
            await viewer.toggleConfig(true);
            await viewer.flush();
        },
        { table: TABLE, seed },
    );

    // Toggle the (pivoted) seed panel to master via its context menu.
    const master = page.locator("#master");
    await master.click({ button: "right" });
    const menu = page.locator("perspective-context-menu");
    await menu.waitFor();
    await menu.locator(".context-menu-item", { hasText: "Master" }).click();

    // `set_edit_mode` lands via an async plugin-config restore.
    await page.waitForFunction((edit_mode) => {
        const plugin = document.querySelector("#master") as any;
        return plugin.model?._edit_mode === edit_mode;
    }, edit_mode);
}

/// Select a row-tree row on the master (row 0 is the group-by TOTAL row,
/// whose empty row path contributes no filter — click a real group row),
/// and wait for its clause to land in the filter bar.
async function select_master_row(page: Page) {
    await page
        .locator("#master")
        .locator("tbody tr:nth-child(2) td")
        .first()
        .click();

    const chips = page.locator(
        "perspective-viewer #global_filter_bar .global-filter-chip",
    );
    await expect(chips).toHaveCount(1);
    return chips;
}

test.describe("Global filter bar clears the originating selection", () => {
    test("chip × deselects the originating master; re-select works after", async ({
        page,
    }) => {
        test.setTimeout(120_000);
        await setup(page);
        const chips = await select_master_row(page);
        expect((await master_selection(page)).areas).toBe(1);

        // Remove the clause from the bar: the chip goes, the detail
        // un-filters, and the master's row highlight is cleared — without
        // any selection-event echo re-adding the filter.
        await page
            .locator(
                "perspective-viewer #global_filter_bar .global-filter-chip-remove",
            )
            .click();

        await expect(chips).toHaveCount(0);
        await wait_deselected(page);

        // The bar stays empty (no `perspective-global-filter` echo).
        await page.waitForTimeout(100);
        await expect(chips).toHaveCount(0);

        // A subsequent selection still works and REPLACES cleanly (the
        // plugin's remove-set memory is retained through `deselect()`).
        await page
            .locator("#master")
            .locator("tbody tr:nth-child(3) td")
            .first()
            .click();

        await expect(chips).toHaveCount(1);
        expect((await master_selection(page)).areas).toBe(1);
    });
});

function master_cell(page: Page, row: number, column = 1) {
    return page
        .locator("#master")
        .locator(`tbody tr:nth-child(${row}) td:nth-of-type(${column})`);
}

async function global_filters(page: Page): Promise<unknown[]> {
    return await page.evaluate(async () => {
        const viewer = document.querySelector("perspective-viewer") as any;
        return (await viewer.saveWorkspace()).global_filters ?? [];
    });
}

async function restore_master(page: Page, config: Record<string, unknown>) {
    await page.evaluate(async (config) => {
        const viewer = document.querySelector("perspective-viewer") as any;
        const panel = document.querySelector("#master")!.getAttribute("slot");
        await viewer.restore(config, { panel });
        await viewer.flush();
    }, config);
}

test.describe("Broadcast panels force their select mode", () => {
    test("a flat master selects, replaces and deselects one row", async ({
        page,
    }) => {
        await setup(
            page,
            { group_rollup_mode: "flat", columns: ["Sales", "Profit"] },
            "SELECT_SINGLE_ROW",
        );

        await master_cell(page, 1).click();
        await expect
            .poll(() => global_filters(page))
            .toEqual([["State", "==", "Alabama"]]);

        await master_cell(page, 2).click();
        await expect
            .poll(() => global_filters(page))
            .toEqual([["State", "==", "Arizona"]]);

        await master_cell(page, 2, 2).click();
        await expect.poll(() => global_filters(page)).toEqual([]);
        await wait_deselected(page);
    });

    test("an ungrouped master highlights a row and broadcasts no filter", async ({
        page,
    }) => {
        await setup(page, { group_by: [] }, "SELECT_SINGLE_ROW");
        await master_cell(page, 2).click();
        await expect(master_cell(page, 2)).toHaveClass(/psp-select-region/);
        expect(await global_filters(page)).toEqual([]);
        await master_cell(page, 2).click();
        await expect(master_cell(page, 2)).not.toHaveClass(/psp-select-region/);
    });

    test("a right-click keeps the selection and a group_by change clears it", async ({
        page,
    }) => {
        await setup(page);
        await select_master_row(page);
        await master_cell(page, 2).click({ button: "right" });
        await page.keyboard.press("Escape");
        expect((await master_selection(page)).tree_id).toEqual(["Alabama"]);
        expect(await global_filters(page)).toHaveLength(1);

        await restore_master(page, { group_by: ["Region"] });
        await expect.poll(() => global_filters(page)).toEqual([]);
    });

    test("a double-click leaves nothing selected or filtered", async ({
        page,
    }) => {
        await setup(page);
        await master_cell(page, 2).dblclick();
        await wait_deselected(page);
        await page.waitForTimeout(200);
        expect(await global_filters(page)).toEqual([]);
    });

    test("a value the master already filters on is broadcast", async ({
        page,
    }) => {
        await setup(page, { filter: [["State", "==", "Texas"]] });
        await master_cell(page, 2).click();
        await expect
            .poll(() => global_filters(page))
            .toEqual([["State", "==", "Texas"]]);
    });

    test("the mode is locked while broadcasting and the panel's own is kept", async ({
        page,
    }) => {
        await setup(page, { plugin_config: { edit_mode: "SELECT_REGION" } });
        const saved = await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer") as any;
            const panel = document
                .querySelector("#master")!
                .getAttribute("slot");
            return (await viewer.save({ panel })).plugin_config;
        });

        expect(saved).toEqual({ edit_mode: "SELECT_REGION" });
        await expect(
            page.locator(
                "#master + perspective-viewer-datagrid-toolbar #edit_mode",
            ),
        ).toHaveClass(/disabled/);

        await restore_master(page, { group_rollup_mode: "flat" });
        const mode = () =>
            page.evaluate(
                () =>
                    (document.querySelector("#master") as any).model._edit_mode,
            );

        expect(await mode()).toEqual("SELECT_SINGLE_ROW");
        await page.evaluate(async () => {
            const viewer = document.querySelector("perspective-viewer") as any;
            await viewer.restoreWorkspace({ masters: [] });
        });

        await expect.poll(mode).toEqual("SELECT_REGION");
    });
});
