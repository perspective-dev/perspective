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

import type { ViewerConfigUpdate } from "@perspective-dev/viewer";
import { test } from "@perspective-dev/test";
import { gotoBasic, renderAndCapture } from "../helpers";

const FIVE_NUMBERS = {
    plugin: "Box Plot",
    columns: ["Sales", "Sales 1", "Sales 2", "Sales 3", "Sales 4"],
    expressions: {
        "Sales 1": '"Sales"',
        "Sales 2": '"Sales"',
        "Sales 3": '"Sales"',
        "Sales 4": '"Sales"',
    },
    aggregates: {
        Sales: "median",
        "Sales 1": "q1",
        "Sales 2": "q3",
        "Sales 3": "min",
        "Sales 4": "max",
    },
} as ViewerConfigUpdate;

test.describe("Box Plot", () => {
    test.beforeEach(async ({ page }) => {
        await gotoBasic(page);
    });

    test("median only", async ({ page }) => {
        await renderAndCapture(page, {
            plugin: "Box Plot",
            columns: ["Sales"],
            aggregates: { Sales: "median" },
            group_by: ["Sub-Category"],
        });
    });

    test("five slots", async ({ page }) => {
        await renderAndCapture(page, {
            ...FIVE_NUMBERS,
            group_by: ["Sub-Category"],
        });
    });

    test("five slots with split_by", async ({ page }) => {
        await renderAndCapture(page, {
            ...FIVE_NUMBERS,
            group_by: ["Category"],
            split_by: ["Region"],
        });
    });

    test("five slots with split_by in grid mode", async ({ page }) => {
        await renderAndCapture(page, {
            ...FIVE_NUMBERS,
            group_by: ["Category"],
            split_by: ["Region"],
            plugin_config: { facet_mode: "grid" },
        });
    });

    test("five slots on a date axis", async ({ page }) => {
        await renderAndCapture(page, {
            ...FIVE_NUMBERS,
            group_by: ["bucket(\"Order Date\", 'M')"],
            expressions: {
                ...FIVE_NUMBERS.expressions,
                "bucket(\"Order Date\", 'M')": "bucket(\"Order Date\", 'M')",
            },
        });
    });
});
