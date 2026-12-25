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

import { HTMLPerspectiveViewerElement } from "@perspective-dev/viewer";
import type {
    DatagridModel,
    DatagridPluginElement,
    EditMode,
    ResolvedEditMode,
} from "../types.ts";
import type { ViewConfig } from "@perspective-dev/client";
import { deselect_row } from "./row_selection.ts";

export const EDIT_MODES: readonly EditMode[] = [
    "READ_ONLY",
    "EDIT",
    "SELECT_ROW",
    "SELECT_COLUMN",
    "SELECT_REGION",
    "SELECT_ROW_TREE",
] as const;

/** The mode a grid of `config` runs in when `mode` is requested. */
export function resolve_edit_mode(
    mode: EditMode,
    config: Partial<ViewConfig>,
): ResolvedEditMode {
    const has_tree =
        (config.group_by?.length ?? 0) > 0 &&
        (config.group_rollup_mode ?? "rollup") === "rollup";

    return mode === "SELECT_ROW_TREE" && !has_tree ? "SELECT_SINGLE_ROW" : mode;
}

/** Whether `mode` selects one row per click. */
export function is_row_click_mode(mode: ResolvedEditMode): boolean {
    return mode === "SELECT_ROW_TREE" || mode === "SELECT_SINGLE_ROW";
}

/** Whether `mode` can be entered, given the current model. */
function isEditModeAvailable(mode: EditMode, model?: DatagridModel): boolean {
    if (mode === "SELECT_ROW_TREE") {
        return !!model && resolve_edit_mode(mode, model._config) === mode;
    }

    if (mode === "EDIT") {
        return model?._update ?? true;
    }

    return true;
}

export function toggle_edit_mode(
    this: DatagridPluginElement,
    mode?: EditMode,
    echo: boolean = true,
): void {
    if (typeof mode === "undefined") {
        let idx = EDIT_MODES.indexOf(this._edit_mode);
        do {
            idx = (idx + 1) % EDIT_MODES.length;
        } while (!isEditModeAvailable(EDIT_MODES[idx], this.model));

        mode = EDIT_MODES[idx];
    } else if (mode === "EDIT" && this.model?._update === false) {
        mode = "READ_ONLY";
    }

    const panel = this.getAttribute("slot") ?? undefined;
    const resolved = resolve_edit_mode(mode, this.model?._config ?? {});
    const is_kept =
        is_row_click_mode(resolved) && this.model?._edit_mode === resolved;

    this._edit_mode = mode;
    if (!is_kept) {
        (this.parentElement as HTMLPerspectiveViewerElement)?.setSelection?.(
            undefined,
            { panel },
        );
    }

    if (this.model && !is_kept) {
        deselect_row.call(this);
        this.model._edit_mode = resolved;
        this.model._selection_state = {
            selected_areas: [],
            dirty: true,
        };
    }

    if (echo) {
        (this.parentElement as HTMLPerspectiveViewerElement)?.restore?.(
            {
                plugin_config: { edit_mode: mode },
            },
            { panel },
        );
    }

    if (this._edit_button !== undefined) {
        this._edit_button.dataset.editMode = resolved;
    }
}

/** Disable the toolbar's edit mode button while the host picks the mode. */
export function lock_edit_mode(
    this: DatagridPluginElement,
    locked: boolean,
): void {
    this._edit_mode_locked = locked;
    this._edit_button?.classList.toggle("disabled", locked);
}

export function toggle_scroll_lock(
    this: DatagridPluginElement,
    force?: boolean,
): void {
    if (typeof force === "undefined") {
        force = !this._is_scroll_lock;
    }

    this._is_scroll_lock = force;
    this.classList.toggle("sub-cell-scroll-disabled", force);
    if (this._scroll_lock !== undefined) {
        this._scroll_lock.classList.toggle("lock-scroll", force);
    }
}
