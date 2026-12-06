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

import { test } from "@perspective-dev/test";
import { gotoBasic, renderAndCapture } from "../helpers";

test.describe("Ridgeline", () => {
    test.beforeEach(async ({ page }) => {
        await gotoBasic(page);
    });

    test("bucketed distribution", async ({ page }) => {
        await renderAndCapture(page, {
            plugin: "Y Area",
            plugin_config: { facet_mode: "ridge" },
            columns: ["Profit"],
            aggregates: { Profit: "count" },
            group_by: ["Profit Bin"],
            split_by: ["Sub-Category"],
            expressions: { "Profit Bin": 'bucket("Profit", 20)' },
            filter: [
                ["Profit", ">", -200],
                ["Profit", "<", 200],
            ],
            columns_config: { Profit: { interpolate: "zero" } },
        });
    });

    test("bucketed date series", async ({ page }) => {
        await renderAndCapture(page, {
            plugin: "Y Area",
            plugin_config: { facet_mode: "ridge" },
            columns: ["Sales"],
            group_by: ["bucket(\"Order Date\", 'M')"],
            split_by: ["Region"],
            expressions: {
                "bucket(\"Order Date\", 'M')": "bucket(\"Order Date\", 'M')",
            },
        });
    });

    for (const color_mode of ["gradient", "series"]) {
        test(`${color_mode} colors`, async ({ page }) => {
            await renderAndCapture(page, {
                plugin: "Y Area",
                plugin_config: { facet_mode: "ridge" },
                columns: ["Sales"],
                group_by: ["Category"],
                split_by: ["Sub-Category"],
                columns_config: { Sales: { color_mode } },
            });
        });
    }

    test("two split_by levels", async ({ page }) => {
        await renderAndCapture(page, {
            plugin: "Y Area",
            plugin_config: { facet_mode: "ridge" },
            columns: ["Sales"],
            group_by: ["Category"],
            split_by: ["Region", "Segment"],
        });
    });

    test("bar ridges", async ({ page }) => {
        await renderAndCapture(page, {
            plugin: "Y Area",
            plugin_config: { facet_mode: "ridge" },
            columns: ["Profit"],
            aggregates: { Profit: "count" },
            group_by: ["Profit Bin"],
            split_by: ["Category"],
            expressions: { "Profit Bin": 'bucket("Profit", 20)' },
            filter: [
                ["Profit", ">", -200],
                ["Profit", "<", 200],
            ],
            columns_config: { Profit: { chart_type: "bar" } },
        });
    });
});
