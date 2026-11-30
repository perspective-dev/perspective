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

/**
 * An implementation of a Perspective Virtual Server for DuckDB.
 *
 * This import is optional, and so must be imported manually from
 * `@perspective-dev/client/virtual_servers/duckdb`, it is not exported from
 * the package root `@perspective-dev/client`
 *
 * @module
 */

import type * as perspective from "@perspective-dev/client";
import { client_runtime } from "../wasm/registry.ts";
import type { TableMetadata } from "../../../dist/ts-rs/TableMetadata.d.ts";
import type { ColumnType } from "../../../dist/ts-rs/ColumnType.d.ts";
import type { ViewConfig } from "../../../dist/ts-rs/ViewConfig.d.ts";
import type {
    ExpressionError,
    TableDescription,
} from "@perspective-dev/client";
import type { ViewConfigUpdate } from "../../../dist/ts-rs/ViewConfigUpdate.d.ts";
import type { ViewWindow } from "../../../dist/ts-rs/ViewWindow.d.ts";
import type { WindowAggSpec } from "../../../dist/ts-rs/WindowAggSpec.d.ts";
import type { Scalar } from "../../../dist/ts-rs/Scalar.d.ts";
import type * as duckdb from "@duckdb/duckdb-wasm";

const NUMBER_AGGS = [
    "sum",
    "count",
    "any_value",
    "arbitrary",
    "array_agg",
    "avg",
    "bit_and",
    "bit_or",
    "bit_xor",
    "bitstring_agg",
    "bool_and",
    "bool_or",
    "countif",
    "favg",
    "fsum",
    "geomean",
    "kahan_sum",
    "last",
    "max",
    "min",
    "product",
    "string_agg",
    "sumkahan",
];

const STRING_AGGS = [
    "count",
    "any_value",
    "arbitrary",
    "first",
    "countif",
    "last",
    "string_agg",
];

const FRAMES = ["rows", "range", "cumulative"];

const WINDOW_AGGREGATES: WindowAggSpec[] = [
    { name: "sum", frames: FRAMES, result_type: "float" },
    { name: "avg", frames: FRAMES, result_type: "float" },
    { name: "count", frames: FRAMES, result_type: "float" },
    { name: "min", frames: FRAMES },
    { name: "max", frames: FRAMES },
    { name: "product", frames: FRAMES, result_type: "float" },
    { name: "median", frames: FRAMES, result_type: "float" },
    // DuckDB spells sample and population variants separately, so both are
    // offered rather than one being picked on the user's behalf.
    { name: "stddev_samp", frames: FRAMES, result_type: "float" },
    { name: "stddev_pop", frames: FRAMES, result_type: "float" },
    { name: "var_samp", frames: FRAMES, result_type: "float" },
    { name: "var_pop", frames: FRAMES, result_type: "float" },
    // Navigation.
    { name: "first_value", frames: FRAMES },
    { name: "last_value", frames: FRAMES },
    { name: "nth_value", frames: FRAMES, offset: true },
    { name: "lag", offset: true },
    { name: "lead", offset: true },
    // Ranking. These take no source column - the window's `order_by` is their
    // input - but Perspective requires one, so the choice of source is
    // immaterial for them.
    { name: "row_number", result_type: "float" },
    { name: "rank", result_type: "float" },
    { name: "dense_rank", result_type: "float" },
    { name: "percent_rank", result_type: "float" },
    { name: "cume_dist", result_type: "float" },
    // `ntile`'s argument is a bucket count rather than a row offset.
    { name: "ntile", offset: true, result_type: "float" },
    // Perspective's own, with no DuckDB equivalent - the SQL translation
    // synthesizes them from `lag` and `first_value`.
    { name: "diff", offset: true, result_type: "float" },
    { name: "rate", frames: ["range"], result_type: "float" },
];

// Arithmetic is undefined for the non-numeric types; ordering and navigation
// are not.
const WINDOW_AGGREGATES_ANY: WindowAggSpec[] = [
    { name: "count", frames: FRAMES, result_type: "float" },
    { name: "min", frames: FRAMES },
    { name: "max", frames: FRAMES },
    { name: "first_value", frames: FRAMES },
    { name: "last_value", frames: FRAMES },
    { name: "nth_value", frames: FRAMES, offset: true },
    { name: "lag", offset: true },
    { name: "lead", offset: true },
    { name: "row_number", result_type: "float" },
    { name: "rank", result_type: "float" },
    { name: "dense_rank", result_type: "float" },
    { name: "percent_rank", result_type: "float" },
    { name: "cume_dist", result_type: "float" },
    { name: "ntile", offset: true, result_type: "float" },
];

const FILTER_OPS = [
    "==",
    "!=",
    "IS DISTINCT FROM",
    "IS NOT DISTINCT FROM",
    ">=",
    "<=",
    ">",
    "<",
    "is null",
    "is not null",
];

// Perspective's canonical string ops (translated to `ILIKE` / `regexp_matches`
// by the SQL builder), plus DuckDB's raw infix pattern ops spliced verbatim.
const STRING_FILTER_OPS = [
    ...FILTER_OPS,
    "begins with",
    "not begins with",
    "contains",
    "not contains",
    "ends with",
    "not ends with",
    "matches",
    "not matches",
    "in",
    "not in",
    "LIKE",
    "NOT LIKE",
    "ILIKE",
    "NOT ILIKE",
];

/**
 * Convert a DuckDB `dtype` to a Perspective `ColumnType`.
 */
function duckdbTypeToPsp(name: string): ColumnType {
    name = name.toLowerCase();

    if (name.startsWith("bool")) {
        return "boolean";
    }

    // 32-bit and narrower - `coerce_column` widens these to `Int32`.
    if (
        ["tinyint", "smallint", "integer", "utinyint", "usmallint"].includes(
            name,
        ) ||
        ["int8", "int16", "int32", "uint8", "uint16"].includes(name)
    ) {
        return "integer";
    }

    // Wider than `Int32`, or fractional - all coerce to `Float64`.
    if (
        ["bigint", "hugeint", "uhugeint", "uinteger", "ubigint"].includes(
            name,
        ) ||
        ["float", "real", "double", "varint", "bignum"].includes(name) ||
        ["int64", "uint32", "uint64", "float32", "float64"].includes(name) ||
        name.startsWith("decimal") ||
        name.startsWith("numeric")
    ) {
        return "float";
    }

    if (name.startsWith("date")) {
        return "date";
    }

    // `timestamp`, `timestamptz`, `timestamp_ns`, and `time`/`timetz`,
    // which coerce to `Timestamp(Millisecond)` rather than to a number.
    if (name.startsWith("time")) {
        return "datetime";
    }

    // Everything else renders as text: `varchar`, `enum(...)` (which
    // arrives dictionary-encoded), `json`, `uuid`, `blob`, `interval`,
    // and the nested types.
    if (!(
        name.startsWith("varchar") ||
        name === "utf8" ||
        name.startsWith("enum") ||
        ["json", "uuid", "blob", "bit", "interval"].includes(name) ||
        name.startsWith("struct") ||
        name.startsWith("map") ||
        name.startsWith("union") ||
        name.endsWith("[]")
    )) {
        // Unknown, not fatal - the column still renders, as text.
        console.warn(`Unknown type '${name}'`);
    }

    return "string";
}

async function runQuery(
    db: duckdb.AsyncDuckDBConnection,
    query: string,
    options: { columns: true },
): Promise<{
    rows: any[];
    columns: string[];
    dtypes: string[];
}>;

async function runQuery(
    db: duckdb.AsyncDuckDBConnection,
    query: string,
    options?: { columns: false },
): Promise<any[]>;

async function runQuery(
    db: duckdb.AsyncDuckDBConnection,
    query: string,
    options: { columns?: boolean } = {},
) {
    query = query.replace(/\s+/g, " ").trim();
    try {
        const result = await db.query(query);
        if (options.columns) {
            return {
                rows: result.toArray(),
                columns: result.schema.fields.map((f) => f.name),
                dtypes: result.schema.fields.map((f) => f.type.toString()),
            };
        }

        return result.toArray();
    } catch (error) {
        console.error("Query error:", error);
        console.error("Query:", query);
        throw error;
    }
}

/**
 * An implementation of Perspective's Virtual Server for `@duckdb/duckdb-wasm`.
 */
export class DuckDBHandler implements perspective.VirtualServerHandler {
    serverInitOptions = { name: "DuckDB Web Worker" };
    private db: duckdb.AsyncDuckDBConnection;
    private sqlBuilder: perspective.GenericSQLVirtualServerModel;
    constructor(db: duckdb.AsyncDuckDBConnection, mod?: typeof perspective) {
        mod ??= client_runtime()?.glue as unknown as
            typeof perspective | undefined;
        if (mod === undefined) {
            throw new Error(
                "perspective-js is not initialized yet: construct a DuckDBHandler once <perspective-viewer> is ready or a Client exists, or pass the wasm module",
            );
        }

        this.db = db;
        this.sqlBuilder = new mod!.GenericSQLVirtualServerModel({
            create_entity: "TEMPORARY TABLE",
            column_separator: "|",
            like_escape_clause: "\\",
            regex_fn: "regexp_matches",
            expand_collapse: true,
        });
    }

    getFeatures(): perspective.Features {
        return {
            group_by: true,
            split_by: true,
            sort: true,
            expressions: true,
            view_derivations: true,
            expand_collapse: true,
            metadata: true,
            window_aggregates: {
                // `ema` is recursive and has no SQL window translation.
                integer: WINDOW_AGGREGATES,
                float: WINDOW_AGGREGATES,
                string: WINDOW_AGGREGATES_ANY,
                date: WINDOW_AGGREGATES_ANY,
                datetime: WINDOW_AGGREGATES_ANY,
                boolean: WINDOW_AGGREGATES_ANY,
            },
            group_rollup_mode: ["rollup", "flat", "total"],
            split_rollup_mode: ["flat", "rollup"],
            filter_ops: {
                integer: FILTER_OPS,
                float: FILTER_OPS,
                string: STRING_FILTER_OPS,
                boolean: FILTER_OPS,
                date: FILTER_OPS,
                datetime: FILTER_OPS,
            },
            aggregates: {
                integer: NUMBER_AGGS,
                float: NUMBER_AGGS,
                string: STRING_AGGS,
                boolean: STRING_AGGS,
                date: STRING_AGGS,
                datetime: STRING_AGGS,
            },
        };
    }

    /**
     * Every table and view of every attached database, named by its
     * relation path - `catalog.table` in a `main` schema, otherwise
     * `catalog.schema.table`.
     */
    async getHostedTables() {
        const query = this.sqlBuilder.getHostedTables();
        const results = await runQuery(this.db, query);
        return results
            .map((row) => row.toJSON())
            .filter((json) => !json.temporary)
            .map((json) =>
                this.entityId(json.database, json.schema, json.name),
            );
    }

    /** The hosted table id of a relation, as `getHostedTables` names it. */
    private entityId(database: string, schema: string, name: string) {
        const catalog = database || "memory";
        const path =
            schema && schema !== "main"
                ? [catalog, schema, name]
                : [catalog, name];

        return this.sqlBuilder.tablePath(path);
    }

    async tableSchema(tableId: string, config?: ViewConfig) {
        const query = this.sqlBuilder.tableSchema(tableId);
        const results = await runQuery(this.db, query);
        const schema = {} as Record<string, ColumnType>;
        for (const result of results) {
            const res = result.toJSON();
            const colName = res.column_name;
            if (!colName.startsWith("__")) {
                schema[colName] = duckdbTypeToPsp(
                    res.column_type,
                ) as ColumnType;
            }
        }

        return schema;
    }

    /**
     * The `COMMENT ON TABLE`, `COMMENT ON VIEW` and `COMMENT ON COLUMN` of
     * each of `names` which has any.
     */
    async tableMetadata(names: string[]) {
        const wanted = new Set(names);
        const metadata = {} as Record<string, TableMetadata>;
        const entry = (row: any) => {
            const id = this.entityId(
                row.database_name,
                row.schema_name,
                row.table_name,
            );

            if (!wanted.has(id)) {
                return undefined;
            }

            return (metadata[id] ??= {});
        };

        const tables = await runQuery(
            this.db,
            `
            SELECT database_name, schema_name, table_name, comment
            FROM duckdb_tables()
            WHERE comment IS NOT NULL
            UNION ALL
            SELECT database_name, schema_name, view_name, comment
            FROM duckdb_views()
            WHERE comment IS NOT NULL AND NOT internal
        `,
        );

        for (const result of tables) {
            const row = result.toJSON();
            const target = entry(row);
            if (target) {
                target.description = row.comment;
            }
        }

        const columns = await runQuery(
            this.db,
            `
            SELECT database_name, schema_name, table_name, column_name, comment
            FROM duckdb_columns()
            WHERE comment IS NOT NULL
        `,
        );

        for (const result of columns) {
            const row = result.toJSON();
            const target = row.column_name.startsWith("__")
                ? undefined
                : entry(row);

            if (target) {
                (target.columns ??= {})[row.column_name] = {
                    description: row.comment,
                };
            }
        }

        return metadata;
    }

    async viewColumnSize(viewId: string, config: ViewConfig) {
        const query = this.sqlBuilder.viewColumnSize(viewId);
        const results = await runQuery(this.db, query);
        const count = Number(Object.values(results[0].toJSON())[0]);
        const gs = config.group_by?.length || 0;
        const is_flat = config.group_rollup_mode === "flat";
        return count - (gs === 0 ? 0 : is_flat ? gs : gs + 1) - 1;
    }

    async viewSize(viewId: string) {
        return await this.runCount(this.sqlBuilder.viewSize(viewId));
    }

    async viewExpand(viewId: string, config: ViewConfig, rowIndex: number) {
        return await this.runCount(
            this.sqlBuilder.viewExpand(viewId, config, rowIndex),
        );
    }

    async viewCollapse(viewId: string, config: ViewConfig, rowIndex: number) {
        return await this.runCount(
            this.sqlBuilder.viewCollapse(viewId, config, rowIndex),
        );
    }

    async viewSetDepth(viewId: string, config: ViewConfig, depth: number) {
        await runQuery(
            this.db,
            this.sqlBuilder.viewSetDepth(viewId, config, depth),
        );
    }

    /** The single integer a `COUNT(*)` query or an `UPDATE` returns. */
    private async runCount(query: string) {
        const results = await runQuery(this.db, query);
        return Number(Object.values(results[0].toJSON())[0]);
    }

    async tableSize(tableId: string) {
        const query = this.sqlBuilder.tableSize(tableId);
        const results = await runQuery(this.db, query);
        return Number(results[0].toJSON()["count_star()"]);
    }

    async tableMakeView(
        tableId: string,
        viewId: string,
        config: ViewConfigUpdate,
    ) {
        // Window order keys need column types for `range` frame emission.
        const schema = Object.keys(config.windows ?? {}).length
            ? await this.tableSchema(tableId)
            : undefined;

        const query = this.sqlBuilder.tableMakeView(
            tableId,
            viewId,
            config,
            schema,
        );

        await runQuery(this.db, query);
    }

    async tableDescribe(
        tableId: string,
        config: ViewConfig,
    ): Promise<TableDescription> {
        let expression_schema = {} as Record<string, ColumnType>;
        const expressions_query = this.sqlBuilder.expressionsDescribe(
            tableId,
            config,
        );

        if (expressions_query !== undefined) {
            try {
                expression_schema = await this.describeQuery(expressions_query);
            } catch (error) {
                return await this.attributeExpressionErrors(
                    tableId,
                    config,
                    error,
                );
            }
        }

        const schema = Object.keys(config.windows ?? {}).length
            ? await this.tableSchema(tableId)
            : undefined;

        const view_query = this.sqlBuilder.tableDescribe(
            tableId,
            config,
            schema,
        );

        let view_schema = {} as Record<string, ColumnType>;
        if (view_query !== undefined) {
            try {
                view_schema = await this.describeQuery(view_query);
            } catch (error) {
                return { config_error: errorMessage(error) };
            }
        }

        return { expression_schema, view_schema };
    }

    /** The planned result columns of one `DESCRIBE` query. */
    private async describeQuery(query: string) {
        const results = await runQuery(this.db, query);
        const schema = {} as Record<string, ColumnType>;
        for (const result of results) {
            const res = result.toJSON();
            if (!res.column_name.startsWith("__")) {
                schema[res.column_name] = duckdbTypeToPsp(
                    res.column_type,
                ) as ColumnType;
            }
        }

        return schema;
    }

    /** Plans each expression on its own to name the ones at fault. */
    private async attributeExpressionErrors(
        tableId: string,
        config: ViewConfig,
        error: unknown,
    ): Promise<TableDescription> {
        const expression_schema = {} as Record<string, ColumnType>;
        const expression_errors = {} as Record<string, ExpressionError>;
        for (const [name, expression] of Object.entries(config.expressions)) {
            const query = this.sqlBuilder.expressionDescribe(
                tableId,
                expression!,
            );

            try {
                const results = await runQuery(this.db, query);
                expression_schema[name] = duckdbTypeToPsp(
                    results[0].toJSON()["column_type"],
                ) as ColumnType;
            } catch (error) {
                expression_errors[name] = {
                    error_message: errorMessage(error),
                    line: 0,
                    column: 0,
                };
            }
        }

        if (Object.keys(expression_errors).length === 0) {
            return { config_error: errorMessage(error) };
        }

        return { expression_schema, expression_errors };
    }

    async viewMakeTable(
        viewId: string,
        tableId: string,
        config: ViewConfig,
        schema?: Record<string, ColumnType>,
    ) {
        const query = this.sqlBuilder.viewMakeTable(
            viewId,
            tableId,
            config,
            await this.tableSchema(viewId),
            schema,
        );

        await runQuery(this.db, query);
    }

    async viewDelete(viewId: string) {
        const query = this.sqlBuilder.viewDelete(viewId);
        await runQuery(this.db, query);
    }

    async viewGetMinMax(
        viewId: string,
        columnName: string,
        config: ViewConfig,
    ) {
        const query = this.sqlBuilder.viewGetMinMax(viewId, columnName, config);
        const results = await runQuery(this.db, query);
        const row = results[0].toJSON();
        let [min, max] = Object.values(row);
        if (typeof min === "bigint") min = Number(min);
        if (typeof max === "bigint") max = Number(max);
        return { min: (min ?? null) as Scalar, max: (max ?? null) as Scalar };
    }

    async viewGetData(
        viewId: string,
        config: ViewConfig,
        schema: Record<string, ColumnType>,
        viewport: ViewWindow,
        dataSlice: perspective.VirtualDataSlice,
    ) {
        const query = this.sqlBuilder.viewGetData(
            viewId,
            config,
            viewport,
            schema,
        );

        const ipc = await this.db.useUnsafe((bindings, conn) =>
            bindings.runQuery(conn, query),
        );

        dataSlice.fromArrowIpc(ipc);
    }
}

function errorMessage(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
}
