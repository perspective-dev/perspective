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

import { CellMetadataRowHeader } from "regular-table/dist/esm/types.js";
import type { DatagridModel } from "../../types.ts";

function group_level(model: DatagridModel, raw_x: number): number {
    const cmd_x = model._command_header_x;
    return cmd_x !== undefined && raw_x > cmd_x ? raw_x - 1 : raw_x;
}

/**
 * Whether a row-header cell sits above its row's own group label.
 */
export function is_ancestor_header(
    model: DatagridModel,
    { row_header_x, y, y0 }: CellMetadataRowHeader,
): boolean {
    const label_level =
        model._config.group_rollup_mode === "flat"
            ? model._config.group_by.length - 1
            : model._ids[y - y0].length;

    return group_level(model, row_header_x) < label_level;
}

/**
 * Classify a `<th>` row-header cell as a tree label, leaf or indent spacer by
 * its position in the row's header path.
 */
export function cell_style_row_header(
    model: DatagridModel,
    td: HTMLElement,
    metadata: CellMetadataRowHeader,
): void {
    const raw_x = metadata.row_header_x ?? 0;
    const cmd_x = model._command_header_x;
    const is_command = cmd_x !== undefined && raw_x === cmd_x;
    td.classList.toggle("psp-command-header", is_command);
    td.classList.toggle(
        "psp-command-header-leaf",
        is_command && !!model._command_header_leaf,
    );

    if (is_command) {
        for (const name of [
            "psp-tree-spacer",
            "psp-tree-label",
            "psp-tree-label-expand",
            "psp-tree-label-collapse",
            "psp-tree-leaf",
        ]) {
            td.classList.remove(name);
        }

        return;
    }

    const x = group_level(model, raw_x);
    const row_header =
        cmd_x === undefined
            ? metadata.row_header
            : metadata.row_header?.filter((_, i) => i !== cmd_x);

    const is_flat = model._config.group_rollup_mode === "flat";
    const label_x = is_flat ? x : last_defined_index(row_header);
    const is_label = metadata.value !== undefined && x === label_x;
    const is_spacer = !is_flat && x < label_x;
    const is_leaf = x >= model._config.group_by.length;
    const depths = model._row_header_depths;
    const next_depth =
        depths?.depths[(metadata.y ?? 0) - depths.start_row + 1] ?? 0;

    const is_collapse = next_depth > x + 1;

    td.classList.toggle("psp-tree-spacer", is_spacer);
    td.classList.toggle("psp-tree-label", is_label && !is_leaf);
    td.classList.toggle(
        "psp-tree-label-expand",
        is_label && !is_leaf && !is_collapse,
    );

    td.classList.toggle(
        "psp-tree-label-collapse",
        is_label && !is_leaf && is_collapse,
    );
    td.classList.toggle("psp-tree-leaf", is_label && is_leaf);
}

function last_defined_index(row_header: unknown[] | undefined): number {
    if (!row_header) {
        return -1;
    }

    for (let i = row_header.length - 1; i >= 0; i--) {
        if (row_header[i] !== undefined) {
            return i;
        }
    }

    return -1;
}
