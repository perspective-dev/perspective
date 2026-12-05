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
import perspective from "../perspective_client";

const RENAMES = {
    "sales 1": '"sales"',
    "sales 2": '"sales"',
    "region 1": '"region"',
    "region 2": '"region"',
    "weight 1": '"weight"',
};

const COPIES = {
    "sales 1": '"sales" + 0',
    "sales 2": '"sales" + 0',
    "region 1": 'lower("region")',
    "region 2": 'lower("region")',
    "weight 1": '"weight" + 0',
};

function data() {
    return {
        id: [1, 2, 3, 4, 5, 6],
        region: ["a", "a", "b", "b", "c", "c"],
        year: ["y20", "y21", "y20", "y21", "y20", "y21"],
        sales: [1.5, 2.5, 3.5, 4.5, 5.5, 6.5],
        weight: [1.5, 2.5, 3.5, 4.5, 5.5, 6.5],
    };
}

async function expect_same(renamed, copied) {
    expect(await renamed.to_columns()).toEqual(await copied.to_columns());
    expect(await renamed.schema()).toEqual(await copied.schema());
}

async function expect_rename_matches_copy(config) {
    const table = await perspective.table(data(), { index: "id" });
    const renamed = await table.view({ ...config, expressions: RENAMES });
    const copied = await table.view({ ...config, expressions: COPIES });
    await expect_same(renamed, copied);
    await table.update({ id: [1], region: ["b"], sales: [10.5] });
    await expect_same(renamed, copied);
    await table.remove([2]);
    await expect_same(renamed, copied);
    await table.update({
        id: [7],
        region: ["d"],
        year: ["y20"],
        sales: [7.5],
        weight: [7.5],
    });

    await expect_same(renamed, copied);
    await renamed.delete();
    await copied.delete();
    await table.delete();
}

((perspective) => {
    test.describe("Expressions which rename a column", function () {
        test("two aggregates of one column under group_by", async function () {
            await expect_rename_matches_copy({
                group_by: ["region"],
                columns: ["sales 1", "sales 2"],
                aggregates: { "sales 1": "sum", "sales 2": "mean" },
            });
        });

        test("two aggregates of one column under group_by and split_by", async function () {
            await expect_rename_matches_copy({
                group_by: ["region"],
                split_by: ["year"],
                columns: ["sales 1", "sales 2"],
                aggregates: { "sales 1": "sum", "sales 2": "mean" },
            });
        });

        test("two aggregates of a string column", async function () {
            await expect_rename_matches_copy({
                group_by: ["year"],
                columns: ["region 1", "region 2"],
                aggregates: {
                    "region 1": "count",
                    "region 2": "distinct count",
                },
            });
        });

        test("a rename as the group_by key", async function () {
            await expect_rename_matches_copy({
                group_by: ["region 1"],
                columns: ["sales", "sales 1"],
            });
        });

        test("a rename as a filter and a hidden sort", async function () {
            await expect_rename_matches_copy({
                group_by: ["region"],
                columns: ["sales"],
                filter: [["sales 1", ">", 2]],
                sort: [["sales 2", "desc"]],
            });
        });

        test("a rename as the argument of weighted mean", async function () {
            await expect_rename_matches_copy({
                group_by: ["region"],
                columns: ["sales"],
                aggregates: { sales: ["weighted mean", ["weight 1"]] },
            });
        });

        test("a rename under split_by only", async function () {
            await expect_rename_matches_copy({
                split_by: ["region 1"],
                columns: ["sales 1"],
            });
        });

        test("a rename in a flat view", async function () {
            await expect_rename_matches_copy({
                columns: ["sales", "sales 1", "region 1"],
            });
        });

        test("a rename as a flat sort and filter", async function () {
            await expect_rename_matches_copy({
                columns: ["region", "sales 1"],
                filter: [["region 1", "!=", "a"]],
                sort: [["sales 2", "desc"]],
            });
        });

        test("two group_by levels on one column", async function () {
            await expect_rename_matches_copy({
                group_by: ["region", "region 1"],
                columns: ["sales"],
            });
        });

        test("group_by and split_by on one column", async function () {
            await expect_rename_matches_copy({
                group_by: ["region"],
                split_by: ["region 1"],
                columns: ["sales"],
            });
        });

        test("expression_schema and get_config keep the rename", async function () {
            const table = await perspective.table(data(), { index: "id" });
            const view = await table.view({
                group_by: ["region"],
                columns: ["sales", "sales 1"],
                expressions: {
                    "sales 1": '"sales"',
                    "weight 1": '"weight"',
                },
                aggregates: {
                    sales: ["weighted mean", ["weight 1"]],
                    "sales 1": "mean",
                },
            });

            expect(await view.expression_schema()).toEqual({
                "sales 1": "float",
                "weight 1": "float",
            });

            const config = await view.get_config();
            expect(config.columns).toEqual(["sales", "sales 1"]);
            expect(config.aggregates).toEqual({
                sales: ["weighted mean", ["weight 1"]],
                "sales 1": "mean",
            });

            await view.delete();
            await table.delete();
        });

        test("a table from an aggregated view has every rename", async function () {
            const table = await perspective.table(data(), { index: "id" });
            const config = {
                group_by: ["region"],
                columns: ["sales 1", "sales 2"],
                aggregates: { "sales 1": "sum", "sales 2": "mean" },
            };

            const renamed = await table.view({
                ...config,
                expressions: RENAMES,
            });

            const copied = await table.view({ ...config, expressions: COPIES });
            const renamed_table = await perspective.table(renamed);
            const copied_table = await perspective.table(copied);
            expect(await renamed_table.schema()).toEqual({
                region: "string",
                "sales 1": "float",
                "sales 2": "float",
            });

            const renamed_view = await renamed_table.view();
            const copied_view = await copied_table.view();
            await expect_same(renamed_view, copied_view);
            await table.update({ id: [1], region: ["b"], sales: [10.5] });
            await expect_same(renamed_view, copied_view);
            await renamed_view.delete();
            await copied_view.delete();
            await renamed_table.delete();
            await copied_table.delete();
            await renamed.delete();
            await copied.delete();
            await table.delete();
        });

        test("a table from a flat view has every rename", async function () {
            const table = await perspective.table(data(), { index: "id" });
            const view = await table.view({
                columns: ["id", "sales", "sales 1"],
                expressions: RENAMES,
            });

            const derived = await perspective.table(view);
            const derived_view = await derived.view();
            const columns = await derived_view.to_columns();
            expect(columns["sales 1"]).toEqual(columns["sales"]);
            await table.update({ id: [1], sales: [10.5] });
            const updated = await derived_view.to_columns();
            expect(updated["sales 1"]).toEqual(updated["sales"]);
            expect(updated["sales 1"][0]).toEqual(10.5);
            await derived_view.delete();
            await derived.delete();
            await view.delete();
            await table.delete();
        });

        test("a flat row delta includes the rename", async function () {
            const table = await perspective.table(data(), { index: "id" });
            const view = await table.view({
                columns: ["id", "sales", "sales 1"],
                expressions: RENAMES,
            });

            const updated = new Promise((resolve) => {
                view.on_update((updated) => resolve(updated.delta), {
                    mode: "row",
                });
            });

            await table.update({ id: [3], sales: [30.5] });
            const delta = await perspective.table(await updated);
            const delta_view = await delta.view();
            expect(await delta_view.to_columns()).toEqual({
                id: [3],
                sales: [30.5],
                "sales 1": [30.5],
            });

            await delta_view.delete();
            await delta.delete();
            await view.delete();
            await table.delete();
        });
    });
})(perspective);
