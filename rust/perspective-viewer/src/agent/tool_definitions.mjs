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

/** The `panel` argument of every tool that targets one panel. */
export const PANEL = {
    type: "string",
    description: "Panel id from `list_panels`; omit to target the active panel",
};

/**
 * Each agent tool's model-facing text and the entitlement that grants it, keyed
 * by the name of its implementation in `./tools`, with either literal
 * `parameters` or a `config` argument whose schema is generated from a Rust
 * type; an `opt_in` tool's entitlement is only granted by name.
 */
export const TOOL_DEFINITIONS = {
    get_schema: {
        entitlement: "read_view",
        description:
            "Get the column schema (column name -> type) and row count of " +
            "the data currently loaded in a panel, plus the table author's " +
            "description of the table (`description`) and of each column " +
            "that has one (`descriptions`), and the names and descriptions " +
            "of its `client` and `server`. Call this before configuring " +
            "the view - column names must match exactly.",
        parameters: {
            type: "object",
            properties: {
                panel: PANEL,
            },
        },
    },
    get_view_config: {
        entitlement: "read_view",
        description:
            "Get a panel's current configuration (plugin, group_by, " +
            "split_by, columns, filter, sort, aggregates, expressions).",
        parameters: {
            type: "object",
            properties: {
                panel: PANEL,
            },
        },
    },
    set_view_config: {
        entitlement: "configure_view",
        description:
            "Apply a partial configuration update to a panel. Only the " +
            "fields provided are changed. Expression columns must be " +
            "declared in `expressions` before being referenced in " +
            "`columns`/`group_by`/etc. A column takes ONE aggregate; for a " +
            "second aggregate of the same column, add an expression that " +
            'is just the column (`{"Average Sales": "\\"Sales\\""}`) ' +
            "and give that name its own `aggregates` entry. `columns` is " +
            "POSITIONAL and every plugin reads the positions differently - " +
            "call `list_plugins` for the active plugin's column roles and " +
            "for what `group_by`/`split_by` draw in it. Returns the full " +
            "configuration after the update is applied and rendered, plus " +
            "`aggregation_changed_types` listing any column whose type " +
            "CHANGED under aggregation (a `date` on the default `count` " +
            "aggregate becomes an integer, so an axis bound to it is no " +
            "longer a date axis).",
        config: {
            schema: "ViewerConfigUpdate",
            description: "A partial ViewerConfigUpdate patch",
            panel: true,
        },
    },
    list_plugins: {
        entitlement: "read_view",
        description:
            "List the visualization plugins registered with this viewer, " +
            "each with the contract it declares: the ROLE each `columns` " +
            "position fills (`columns[i]` fills `roles[i]`; extra columns " +
            "repeat the last role), how many columns it requires, and what " +
            "`group_by` and `split_by` draw in it. Use one of these exact " +
            "names as the `plugin` field of set_view_config, and read its " +
            "roles before writing `columns` - the same array means " +
            "different things in different plugins.",
        parameters: {
            type: "object",
            properties: {},
        },
    },
    validate_expression: {
        entitlement: "read_view",
        description:
            "Validate an ExprTK expression against a panel's table without " +
            'applying it. ExprTK examples: `"Sales" - "Profit"`, ' +
            "`if(\"Discount\" > 0.2, 'High', 'Low')`, `bucket(\"Order " +
            "Date\", 'M')`. Column references are double-quoted; string " +
            "literals are single-quoted. Use this to iterate on an " +
            "expression before committing it via set_view_config's " +
            "`expressions` field.",
        parameters: {
            type: "object",
            properties: {
                expression: {
                    type: "string",
                    description: "The ExprTK expression to validate",
                },
                panel: PANEL,
            },
            required: ["expression"],
        },
    },
    get_style_schema: {
        entitlement: "read_view",
        description:
            "Get the active plugin's DECLARED style schema: the valid " +
            "`plugin_config` keys, and - when `column` is given - the " +
            "valid `columns_config` keys for that column. These are " +
            "value-dependent (they vary by plugin, column type and current " +
            "state), so call this before writing `plugin_config` or " +
            "`columns_config` via set_view_config. Plugins that declare no " +
            "schema return null sections - keys then pass through " +
            "unvalidated.",
        parameters: {
            type: "object",
            properties: {
                column: {
                    type: "string",
                    description:
                        "An active column name (see get_view_config " +
                        "`columns`)",
                },
                panel: PANEL,
            },
        },
    },
    list_panels: {
        entitlement: "read_view",
        description:
            "List the panels (independent side-by-side views) in this " +
            "viewer's dashboard layout, and which one is active. View " +
            "tools target the active panel unless given a `panel` argument.",
        parameters: {
            type: "object",
            properties: {},
        },
    },
    add_panel: {
        entitlement: "manage_layout",
        description:
            "Add a new independent panel to the dashboard layout, " +
            "configured with the given view config - same fields as " +
            "set_view_config, plus `table`, which is REQUIRED (a new panel " +
            "must bind a data table). `columns` is also REQUIRED: omitting " +
            "it would display every column in the table. Compose the " +
            "panel's COMPLETE configuration (plugin, columns, group_by, " +
            "expressions, ...) in this one call. Returns the new panel's " +
            "id and resulting configuration. To duplicate an existing " +
            "panel, pass a config obtained from get_view_config. `columns` " +
            "is POSITIONAL - see `list_plugins` for the chosen plugin's " +
            "roles.",
        config: {
            schema: "ViewerConfigInitial",
            description:
                "The new panel's ViewerConfigInitial (`table` and " +
                "`columns` required)",
            require: ["table", "columns"],
        },
    },
    remove_panel: {
        entitlement: "manage_layout",
        description:
            "Remove a panel by id, disposing its view. Removing every " +
            "panel leaves an empty viewer.",
        parameters: {
            type: "object",
            properties: {
                panel: {
                    type: "string",
                    description: "Panel id from `list_panels`",
                },
            },
            required: ["panel"],
        },
    },
    activate_panel: {
        entitlement: "manage_layout",
        description:
            "Make a panel active: the target of the settings sidebar and " +
            "of view tools called without a `panel` argument.",
        parameters: {
            type: "object",
            properties: {
                panel: {
                    type: "string",
                    description: "Panel id from `list_panels`",
                },
            },
            required: ["panel"],
        },
    },
    get_workspace: {
        entitlement: "read_view",
        description:
            "Get the dashboard's workspace state: the `layout` tree " +
            "arranging the panels, each panel's `title`, `plugin` and " +
            "`table`, the active panel, and the element-level " +
            "`derived_tables`, `masters`, `global_filters` and `palette`. " +
            "Call this before `set_workspace` - its `layout` must name " +
            "every panel id listed here.",
        parameters: {
            type: "object",
            properties: {},
        },
    },
    set_workspace: {
        entitlement: "manage_layout",
        description:
            "Apply a field-wise update to the dashboard's workspace state; " +
            "absent fields are unchanged and `null` resets. `layout` " +
            "arranges the panels into a grid: nested `split-layout`s " +
            "(`orientation` `horizontal` = side by side, `vertical` = " +
            "stacked; `sizes` are fractions summing to 1, one per child) " +
            "whose leaves are `tab-layout` stacks of panel ids, naming " +
            "EVERY panel exactly once. `derived_tables` is the COMPLETE " +
            "set of derived tables (keep existing entries), each a " +
            "pivoted/filtered view of `table` that panels can then bind by " +
            "name via add_panel. `masters` are panels whose row selection " +
            "cross-filters the others through `global_filters`. Panels " +
            "themselves are created and removed with add_panel / " +
            "remove_panel. Returns the workspace state after the update.",
        config: {
            schema: "WorkspaceConfigUpdate",
            description: "A partial WorkspaceConfigUpdate (`panels` excluded)",
            omit: ["panels"],
        },
    },
    search_docs: {
        entitlement: "read_docs",
        description:
            "Search the reference documentation: Perspective features, " +
            "configuration fields, expression syntax, plugin capabilities, " +
            "and any host-supplied data definitions. Queries are " +
            "keyword-matched - prefer concrete terms (e.g. `expressions " +
            "bucket date`, not full sentences), and re-query with " +
            "different keywords if the results look irrelevant.",
        parameters: {
            type: "object",
            properties: {
                query: {
                    type: "string",
                    description: "Keyword search query",
                },
                limit: {
                    type: "integer",
                    description: "Maximum results (default 4)",
                },
            },
            required: ["query"],
        },
    },
    run_script: {
        entitlement: "execute_code",
        opt_in: true,
        description:
            "Run a JavaScript ES module in an isolated sandbox to create " +
            "(or replace) the hosted table `name` from external data: " +
            "fetch or poll an HTTP API, open a WebSocket, or `import()` a " +
            "client library from a CDN such as esm.sh. The source is a " +
            "whole module, NOT a function body: never `return` data (a " +
            "top-level `return` is a syntax error). Instead the module " +
            "loads rows by calling the global `psp.emit(data)` with an " +
            "array of row objects, an object of column arrays, a CSV " +
            "string, or Arrow IPC bytes (`ArrayBuffer`/`Uint8Array`). The " +
            "first emit creates the table and infers its column types; " +
            "later emits append rows (or upsert by the table's `index`), " +
            "and `psp.emit(data, {replace: true})` swaps the entire " +
            "contents - use it to re-emit a polled snapshot that has no " +
            "key column. Keep the table live with `setInterval` or an open " +
            "socket. `psp.log(...)` and `console.log` lines are returned " +
            "to you. The module runs in a Web Worker with a `null` origin: " +
            "there is NO DOM (`document`, `window` and `DOMParser` do not " +
            "exist - import an HTML parser from a CDN to read HTML), no " +
            "access to this page, and `fetch` only reaches servers whose " +
            "CORS headers allow any origin. Once the first emit has " +
            "loaded, this tool's result reports the table's schema and row " +
            "count; if the module throws, or emits nothing within " +
            "`start_timeout_ms`, the result is an error with the script " +
            "log. Display the table with `add_panel` using `table: name`. " +
            "Re-running an existing `name` stops its script and replaces " +
            "its table.",
        parameters: {
            type: "object",
            properties: {
                name: {
                    type: "string",
                    description:
                        "Name of the table to create; also identifies the " +
                        "script",
                },
                source: {
                    type: "string",
                    description:
                        "The complete ES module source, NOT a function " +
                        "body. Top-level `await` and `import` work and " +
                        "`psp` is a global. Never `return` data - pass it " +
                        "to `psp.emit()`. Example: `const json = await " +
                        "(await " +
                        'fetch("https://example.com/data.json")).json(); ' +
                        "psp.emit(json.items.map((x) => ({ name: x.name, " +
                        "value: x.value })));`",
                },
                table: {
                    type: "object",
                    description:
                        "Table options: `index` (a column name, or a list " +
                        "of names, keying rows so re-emitted rows update " +
                        "in place) and `limit` (maximum rows kept, oldest " +
                        "dropped first)",
                    properties: {
                        index: {
                            anyOf: [
                                {
                                    type: "string",
                                },
                                {
                                    type: "array",
                                    items: {
                                        type: "string",
                                    },
                                },
                            ],
                        },
                        limit: {
                            type: "integer",
                        },
                    },
                },
                start_timeout_ms: {
                    type: "integer",
                    description:
                        "Milliseconds to wait for the first emit (default " +
                        "30000, max 120000)",
                },
            },
            required: ["name", "source"],
        },
    },
    list_scripts: {
        entitlement: "execute_code",
        opt_in: true,
        description:
            "List the scripts started by `run_script`, each with its table " +
            "name, status (`running` = the module body is still executing; " +
            "`finished` = the module body completed, but timers and " +
            "sockets it opened keep updating its table; `stopped`), table " +
            "schema and row count, emit count, last error and recent log " +
            "lines.",
        parameters: {
            type: "object",
            properties: {},
        },
    },
    stop_script: {
        entitlement: "execute_code",
        opt_in: true,
        description:
            "Stop a script started by `run_script`. Its table keeps the " +
            "rows already loaded unless `drop_table` is true; dropping " +
            "fails while a panel still displays the table, so remove those " +
            "panels first.",
        parameters: {
            type: "object",
            properties: {
                name: {
                    type: "string",
                    description: "The script's table name",
                },
                drop_table: {
                    type: "boolean",
                    description:
                        "Also delete the script's table (default false)",
                },
            },
            required: ["name"],
        },
    },
};

/** The message appended to a turn's final budgeted model request. */
export const NUDGE =
    "This is the final model request of this turn's budget. Do not call " +
    "more tools - answer now with a short summary of what was done and " +
    "what, if anything, remains.";

/** The descriptions `get_style_schema` gives each kind of style control. */
export const STYLE_DESCRIPTIONS = {
    font:
        "A CSS font family: a generic keyword (`inherit`, `monospace`, " +
        "`sans-serif`, `serif`, `system-ui`) or an installed font name",
    font_size: "Font size in CSS pixels",
    bold: "Bold text",
    italic: "Italic text",
    alignment:
        "Anchor cell of a 3×3 grid: a corner " +
        "`top-left|top-right|bottom-left|bottom-right`, an edge " +
        "`top|left|right|bottom`, or `center`",
    alignment_corners:
        "Anchor corner of a 3×3 grid: `top-left`, `top-right`, " +
        "`bottom-left` or `bottom-right`",
    color:
        "A CSS color (`#rrggbb`, `rgb()`), or a host-defined named color " +
        "`var(--psp-user--color-<name>)`",
    palette:
        "Ordered discrete color palette, cycled over the column's " +
        "categories/series: a CSS `linear-gradient(to right, #rrggbb, " +
        "#rrggbb, …)` of N colors WITHOUT positions, or a host-defined " +
        "named palette `var(--psp-user--palette-<name>)`",
    gradient:
        "Multi-stop color gradient: a CSS `linear-gradient(to right, " +
        "#rrggbb P%, …)` with positioned stops (direction normalized to " +
        "`to right`; stops[0] maps to the most negative value), or a " +
        "host-defined named gradient `var(--psp-user--gradient-<name>)`",
    gradient_discrete:
        "Multi-stop color gradient: a CSS `linear-gradient(to right, " +
        "#rrggbb P%, …)` with positioned stops (direction normalized to " +
        "`to right`; stops[0] maps to the most negative value), or a " +
        "host-defined named gradient `var(--psp-user--gradient-<name>)` — " +
        "exactly 2 stops (the negative and positive colors)",
    date_format:
        "Datetime display format, a subset of " +
        "`Intl.DateTimeFormatOptions`: either `dateStyle`/`timeStyle` " +
        "presets or per-part fields (`weekday`, `year`, `month`, `day`, " +
        "`hour`, `minute`, `second`, `fractionalSecondDigits`), never " +
        "both, plus optional `timeZone` and `hour12`; a missing display " +
        "field is not shown",
    chart_type: "Per-series glyph override",
    stack: "Series stack group",
    number_format: "Intl.NumberFormat-style options",
    aggregate_depth: "Group-by rollup depth override",
};
