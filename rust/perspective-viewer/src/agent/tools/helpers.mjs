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

/** The message of anything thrown. */
export const messageOf = (error) => error?.message ?? String(error);

/** A list of names as the model reads it. */
export const quoted = (names) =>
    `[${names.map((x) => JSON.stringify(x)).join(", ")}]`;

/** Fails with the current panel ids unless `panel` names one, or is omitted and any exist. */
export function requirePanel(viewer, panel) {
    const names = viewer.getPanelNames();
    if (panel != null && !names.includes(panel)) {
        throw new Error(
            `Unknown panel \`${panel}\` - current panels: ${quoted(names)}`,
        );
    }

    if (names.length === 0) {
        throw new Error("No panel - the viewer has no data loaded yet");
    }
}

/** `error` with a pointer to `search_docs`. */
export const withDocsHint = (error) =>
    new Error(
        `${messageOf(error)} If a field or value was rejected, its reference ` +
            "documentation is available - call `search_docs` with the failing " +
            "field or function name.",
    );

/** A panel's config, naming a derived table rather than inlining it. */
export async function panelConfig(viewer, panel) {
    const config = await viewer.save({ panel });
    if (typeof config.table !== "string") {
        const table = await viewer.getTable({ panel });
        config.table = await table.get_name();
    }

    return config;
}

/** The columns of `config` whose type aggregation changed. */
async function retypedColumns(viewer, panel, config) {
    const { group_by, split_by, aggregates, group_rollup_mode } = config;
    const { expressions, windows } = config;
    const columns = config.columns.filter((x) => x !== null);
    const source = { columns, expressions, windows };
    const table = await viewer.getTable({ panel });
    const [before, after] = await Promise.all([
        table.describe(source),
        table.describe({
            ...source,
            group_by,
            split_by,
            aggregates,
            group_rollup_mode,
        }),
    ]);

    const from = before.view_schema ?? {};
    const to = after.view_schema ?? {};
    return columns
        .filter((name) => from[name] && to[name] && from[name] !== to[name])
        .map((name) => ({
            name,
            type: to[name],
            source_type: from[name],
            aggregate: aggregates?.[name] ?? null,
        }));
}

/** `aggregation_changed_types` for `config`, or nothing when no type changed. */
export async function retypedNote(viewer, panel, config) {
    const retyped = await retypedColumns(viewer, panel, config);
    return retyped.length > 0 ? { aggregation_changed_types: retyped } : {};
}

/** The names of the tables hosted by the active panel's client, if known. */
export async function hostedTableNames(viewer) {
    try {
        const client = await viewer.getClient();
        return await client.get_hosted_table_names();
    } catch {
        return undefined;
    }
}

/** The model-facing summary of a `saveWorkspace()` token. */
export function workspaceSummary(viewer, token) {
    const panels = Object.entries(token.panels ?? {}).map(([id, config]) => [
        id,
        {
            title: config.title ?? null,
            plugin: config.plugin ?? null,
            table: config.table ?? null,
        },
    ]);

    return {
        active: viewer.getActivePanel(),
        layout: token.layout ?? null,
        panels: Object.fromEntries(panels),
        derived_tables: token.derived_tables ?? {},
        masters: token.masters ?? [],
        global_filters: token.global_filters ?? [],
        palette: token.palette ?? {},
    };
}
