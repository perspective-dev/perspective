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
    PerspectiveSelectDetail,
    type DatagridModel,
    type DatagridPluginElement,
} from "../types.ts";
import getCellConfig from "../get_cell_config.ts";

/** Whether two row ids, or two of their keys, are equal. */
export function same_key(a: unknown, b: unknown): boolean {
    if (Array.isArray(a) && Array.isArray(b)) {
        return a.length === b.length && a.every((v, i) => same_key(v, b[i]));
    }

    return a === b;
}

function row_id(model: DatagridModel, y: number): unknown[] | undefined {
    return model._ids[y - (model._last_window?.start_row ?? 0)];
}

/** Whether row `y` is the selected row. */
export function is_row_selected(model: DatagridModel, y: number): boolean {
    return (
        model._tree_selection_id !== undefined &&
        same_key(row_id(model, y), model._tree_selection_id)
    );
}

function dispatch(
    plugin: DatagridPluginElement,
    detail: PerspectiveSelectDetail,
): void {
    detail.panel = plugin.getAttribute("slot") ?? undefined;
    plugin.parentElement?.dispatchEvent(
        new CustomEvent<PerspectiveSelectDetail>("perspective-global-filter", {
            bubbles: true,
            composed: true,
            detail,
        }),
    );
}

/** Select row `y` in place of any other, unless superseded while it is read. */
export async function select_row(
    this: DatagridPluginElement,
    y: number,
): Promise<void> {
    const model = this.model!;
    const id = row_id(model, y);
    model._tree_selection_id = id;
    const { row, column_names, config } = await getCellConfig(
        model,
        y,
        undefined,
    );

    if (model._tree_selection_id !== id) {
        return;
    }

    const removed = model._last_select?.insertConfigs ?? [];
    model._last_select = new PerspectiveSelectDetail(
        true,
        row,
        column_names,
        removed,
        [config],
    );

    dispatch(this, model._last_select);
}

/** Clear the selected row and retract its filters, if there is one. */
export function deselect_row(this: DatagridPluginElement): void {
    const model = this.model!;
    const last = model._last_select;
    if (model._tree_selection_id === undefined) {
        return;
    }

    model._tree_selection_id = undefined;
    model._last_select = undefined;
    if (last) {
        dispatch(
            this,
            new PerspectiveSelectDetail(
                false,
                last.row,
                [],
                last.insertConfigs,
                [],
            ),
        );
    }
}
