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
    panelConfig,
    quoted,
    retypedNote,
    withDocsHint,
} from "./helpers.mjs";

export default async function ({ config }, { viewer }) {
    if (config.table == null) {
        const names = await hostedTableNames(viewer);
        const available = names ? ` - available tables: ${quoted(names)}` : "";
        throw withDocsHint(
            `Invalid panel config: missing field \`table\`${available}`,
        );
    }

    if (!Array.isArray(config.columns) || config.columns.length === 0) {
        throw new Error(
            "Invalid panel config: a new panel requires a non-empty " +
                "`columns` list (omitting it would display every column in " +
                "the table). Choose the columns - including any " +
                "`expressions` names - this panel should display.",
        );
    }

    const before = viewer.getPanelNames();
    let panel;
    try {
        panel = await viewer.addPanel(config);
    } catch (error) {
        for (const name of viewer.getPanelNames()) {
            if (!before.includes(name)) {
                await viewer.removePanel(name).catch(() => {});
            }
        }

        throw withDocsHint(error);
    }

    const applied = await panelConfig(viewer, panel);
    return {
        panel,
        config: applied,
        ...(await retypedNote(viewer, panel, applied)),
    };
}
