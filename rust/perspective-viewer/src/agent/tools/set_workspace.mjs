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

import {
    hostedTableNames,
    messageOf,
    quoted,
    withDocsHint,
    workspaceSummary,
} from "./helpers.mjs";

const NULLABLE = ["active", "masters", "global_filters", "palette"];

function placedPanels(layout) {
    return [
        ...(layout?.tabs ?? []),
        ...(layout?.children ?? []).flatMap(placedPanels),
    ];
}

function checkLayout(viewer, layout) {
    if (layout?.type && !layout.tabs && !layout.children) {
        return;
    }

    const placed = placedPanels(layout);
    const missing = viewer.getPanelNames().filter((x) => !placed.includes(x));
    if (missing.length > 0) {
        throw new Error(
            `Invalid layout: panels ${quoted(missing)} are missing - name ` +
                "every panel, or remove it first with `remove_panel`",
        );
    }
}

async function checkDerived(viewer, snapshot, derived) {
    const current = Object.keys(snapshot.derived_tables ?? {}).sort();
    const read = Object.values(snapshot.panels ?? {}).map((x) => x.table);
    const dropped = current.filter(
        (x) => read.includes(x) && !Object.hasOwn(derived, x),
    );
    if (dropped.length > 0) {
        throw new Error(
            "`derived_tables` is the COMPLETE set of derived tables, not a " +
                `patch: ${quoted(dropped)} are read by panels and must stay ` +
                `in it (current derived tables: ${quoted(current)})`,
        );
    }

    const hosted = await hostedTableNames(viewer);
    if (!hosted) {
        return;
    }

    const loaded = hosted.filter((x) => !current.includes(x));
    for (const [name, config] of Object.entries(derived)) {
        const parent = config?.table;
        if (
            typeof parent === "string" &&
            !Object.hasOwn(derived, parent) &&
            !loaded.includes(parent)
        ) {
            throw new Error(
                `Derived table \`${name}\` reads unknown table ` +
                    `\`${parent}\` - its \`table\` must be a loaded table ` +
                    "or another entry in `derived_tables` (loaded tables: " +
                    `${quoted(loaded)})`,
            );
        }
    }
}

function rollbackOf(snapshot, update) {
    const rollback = {};
    for (const key of Object.keys(update)) {
        if (NULLABLE.includes(key)) {
            rollback[key] = snapshot[key] ?? null;
        } else if (key === "derived_tables") {
            rollback[key] = snapshot[key] ?? {};
        } else if (key === "layout" && snapshot[key]) {
            rollback[key] = snapshot[key];
        }
    }

    return rollback;
}

export default async function ({ config }, { viewer }) {
    if ("panels" in config) {
        throw new Error(
            "`panels` cannot be set with set_workspace - create, configure " +
                "and remove panels with `add_panel`, `set_view_config` and " +
                "`remove_panel`, then arrange them with `layout`.",
        );
    }

    if ("layout" in config) {
        checkLayout(viewer, config.layout);
    }

    const snapshot = await viewer.saveWorkspace({ full_palette: true });
    if ("derived_tables" in config) {
        await checkDerived(viewer, snapshot, config.derived_tables ?? {});
    }

    try {
        await viewer.restoreWorkspace(config);
    } catch (error) {
        try {
            await viewer.restoreWorkspace(rollbackOf(snapshot, config));
        } catch (rollback_error) {
            throw new Error(
                `${messageOf(error)} (restoring the previous workspace also ` +
                    `failed: ${messageOf(rollback_error)})`,
            );
        }

        throw withDocsHint(error);
    }

    const token = await viewer.saveWorkspace({ full_palette: true });
    return workspaceSummary(viewer, token);
}
