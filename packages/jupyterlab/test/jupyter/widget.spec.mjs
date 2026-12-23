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

import { expect } from "@perspective-dev/test";
import path from "path";
import {
    default_body,
    add_and_execute_cell,
    assert_no_error_in_cell,
    assert_python_eventually,
    execute_all_cells,
    test_jupyter,
    describe_jupyter,
} from "./utils.mjs";

import { fileURLToPath } from "url";
import { dirname } from "path";

const __dirname = dirname(fileURLToPath(import.meta.url));

const SETUP = [
    "client = perspective.Server().new_local_client()",
    "table = client.table(arrow_data, name='data')",
    "viewer = perspective.widget.PerspectiveViewer()",
];

const expect_shape = async (page, columns, rows) => {
    await expect
        .poll(() =>
            page
                .locator("regular-table thead tr")
                .first()
                .evaluate((tr) => tr.childElementCount),
        )
        .toEqual(columns);

    await expect(page.locator("regular-table tbody tr")).toHaveCount(rows);
};

describe_jupyter(
    () => {
        test_jupyter(
            "Open arrow and csv from file browser",
            [],
            async ({ page }) => {
                // Lumino tab ids (`#tab-key-N-M`) shift with the installed
                // extension set — select the File Browser by accessible name,
                // and only click if not already selected (a click on the
                // active tab collapses the sidebar).
                const file_browser = page.getByRole("tab", {
                    name: /File Browser/,
                });

                if (
                    (await file_browser.getAttribute("aria-selected")) !==
                    "true"
                ) {
                    await file_browser.click();
                }

                // The `data-file-type="arrow"` attribute is itself part of
                // the labextension contract (`addFileType`), and Perspective
                // is `defaultFor` arrow so a double-click opens it with the
                // Perspective factory. (The right-click → "Open With" →
                // "Perspective-Arrow" path proved flaky under lumino's
                // hover-submenu timing and tests jlab core, not this
                // extension.)
                await page
                    .locator(`.jp-DirListing-item[data-file-type="arrow"]`)
                    .dblclick();

                const num_columns = await page
                    .locator("regular-table thead tr")
                    .first()
                    .evaluate((tr) => tr.childElementCount);

                expect(num_columns).toEqual(14);
                await expect(
                    page.locator("regular-table tbody tr"),
                ).toHaveCount(5);
            },
        );

        test_jupyter(
            "PerspectivePanel shows its data with its config",
            [
                "perspective.widget.PerspectivePanel(arrow_data, columns=['f64', 'str'])",
            ],
            async ({ page }) => {
                await default_body(page);
                await expect_shape(page, 2, 5);
            },
        );

        test_jupyter(
            "PerspectiveWorkspace shows the panels in its layout",
            [
                [
                    ...SETUP,
                    "panels = {'one': {'table': 'data', 'columns': ['f64', 'str', 'datetime']}}",
                    "layout = {'type': 'tab-layout', 'tabs': ['one']}",
                    "perspective.widget.PerspectiveWorkspace(client, panels=panels, layout=layout)",
                ].join("\n"),
            ],
            async ({ page }) => {
                await default_body(page);
                await expect_shape(page, 3, 5);
            },
        );

        test_jupyter(
            "PerspectiveWorkspace shows no panel without a layout",
            [
                [
                    ...SETUP,
                    "viewer = perspective.widget.PerspectiveWorkspace(table)",
                    "viewer",
                ].join("\n"),
            ],
            async ({ page }) => {
                await execute_all_cells(page);
                const passed = await assert_python_eventually(
                    page,
                    "assert viewer.workspace['version'] and viewer.workspace['panels'] == {}",
                );

                expect(passed).toBe(true);
                await expect(page.locator("regular-table")).toHaveCount(0);
            },
        );

        test_jupyter(
            "Shows a table of a loaded client",
            [
                [
                    ...SETUP,
                    "viewer.load(client)",
                    "viewer.restore({'table': 'data', 'columns': ['f64', 'str', 'datetime']})",
                ].join("\n"),
                "viewer",
                "table.update(arrow_data)",
            ],
            async ({ page }) => {
                await default_body(page);
                await expect_shape(page, 3, 10);
            },
        );

        test_jupyter(
            "Shows a loaded table",
            [[...SETUP, "viewer.load(table)"].join("\n"), "viewer"],
            async ({ page }) => {
                await default_body(page);
                await expect_shape(page, 14, 5);
            },
        );

        test_jupyter(
            "Shows a table of an AsyncClient",
            [
                [
                    ...SETUP,
                    "import asyncio",
                    "session = perspective.ProxySession(client, lambda msg: asyncio.create_task(remote.handle_response(msg)))",
                    "remote = perspective.AsyncClient(session.handle_request_async)",
                    "viewer.load(remote)",
                    "viewer.restore({'table': 'data'})",
                ].join("\n"),
                "viewer",
            ],
            async ({ page }) => {
                await default_body(page);
                await expect_shape(page, 14, 5);
            },
        );

        test_jupyter(
            "Mirrors a table and follows its updates",
            [
                [
                    ...SETUP,
                    "viewer.load(client, mirror=['data'])",
                    "viewer.restore({'table': 'data'})",
                ].join("\n"),
                "viewer",
                "table.update(arrow_data)",
            ],
            async ({ page }) => {
                await default_body(page);
                await expect_shape(page, 14, 10);
            },
        );

        test_jupyter(
            "Replies reach the kernel",
            [
                [
                    ...SETUP,
                    "viewer.load(client)",
                    "viewer.restore({'table': 'data', 'columns': ['ui8']})",
                    "future = viewer.export(method='csv')",
                ].join("\n"),
                "viewer",
            ],
            async ({ page }) => {
                await default_body(page);
                await add_and_execute_cell(
                    page,
                    "print('REPLIED', (await future).splitlines()[0])",
                );

                await expect(
                    page.locator(".jp-OutputArea-output", {
                        hasText: `REPLIED "ui8"`,
                    }),
                ).toBeVisible();
            },
        );

        test_jupyter(
            "Changes in the browser reach the kernel",
            [
                [
                    ...SETUP,
                    "viewer.load(client)",
                    "viewer.restore({'table': 'data'})",
                ].join("\n"),
                "viewer",
            ],
            async ({ page }) => {
                const viewer = await default_body(page);
                await viewer.evaluate((viewer) =>
                    viewer.restore({ group_by: ["str"] }),
                );

                const passed = await assert_python_eventually(
                    page,
                    "assert [x['group_by'] for x in viewer.workspace['panels'].values()] == [['str']]",
                );

                expect(passed).toBe(true);
            },
        );

        // *************************
        // UTILS
        // *************************
        test_jupyter(
            "Run in Cell - Assert in Cell working",
            [],
            async ({ page }) => {
                await execute_all_cells(page);

                // assert_no_error_in_cell runs add_and_execute_cell internally so only need to check one
                const error_cells_dont_exist = await assert_no_error_in_cell(
                    page,
                    "raise Exception('anything')",
                );
                expect(error_cells_dont_exist).toBe(false);
            },
        );
    },
    { name: "Simple", root: path.join(__dirname, "..", "..") },
);
