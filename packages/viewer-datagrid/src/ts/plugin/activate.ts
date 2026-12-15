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

import { style_selected_column } from "../style_handlers/column_header.ts";
import {
    createMousedownListener,
    createClickListener,
    createDblclickListener,
} from "../event_handlers/header_click.ts";

import {
    createFocusinListener,
    createFocusoutListener,
} from "../event_handlers/focus.ts";
import { createEditPointerdownListener } from "../event_handlers/edit_focus.ts";
import {
    createKeydownListener,
    createEditClickListener,
} from "../event_handlers/click.ts";

import { createModel } from "../model/create.ts";
import { createDispatchClickListener } from "../event_handlers/dispatch_click.ts";

import {
    addAreaMouseSelection,
    type OnSelectCallback,
} from "../event_handlers/select_region.ts";
import { add_touch_gestures } from "../event_handlers/touch_gestures.ts";

import { createConsolidatedStyleListener } from "../style_handlers/consolidated.ts";
import { install_command_listeners } from "../commands.ts";

import getCellConfig from "../get_cell_config.ts";

import type { View } from "@perspective-dev/client";
import {
    type DatagridPluginElement,
    type SelectedPositionMap,
    type SelectionArea,
    PerspectiveSelectDetail,
} from "../types.ts";

import type { HTMLPerspectiveViewerElement } from "@perspective-dev/viewer";

interface ToggleColumnSettingsEvent extends CustomEvent {
    detail: {
        column_name: string | null;
        open: boolean;
    };
}

/**
 * Lazy initialize this plugin with various listeners.
 */
export async function activate(
    this: DatagridPluginElement,
    view: View,
): Promise<void> {
    const viewer = this.parentElement as HTMLPerspectiveViewerElement;
    const panel = this.getAttribute("slot") ?? undefined;
    const table = await viewer.getTable({ panel });

    if (!this._initialized) {
        this.innerHTML = "";
        this.shadowRoot!.appendChild(this.regular_table);

        this.model = await createModel.call(
            this,
            this.regular_table,
            table,
            view,
        );

        if (!this.model) {
            return;
        }

        const model = this.model;
        const regularTable = this.regular_table;
        const onSelect: OnSelectCallback = async (
            area: SelectionArea,
            isDeselect: boolean,
        ) => {
            if (model._edit_mode !== "SELECT_ROW_TREE") {
                return;
            }

            // Store the selected row identity on the model so it persists
            // even when the selected row scrolls out of the viewport.
            if (isDeselect) {
                model._tree_selection_id = undefined;
            } else {
                const idx = area.y0 - (model._last_window?.start_row ?? 0);
                if (idx >= 0 && idx < model._ids.length) {
                    model._tree_selection_id = model._ids[idx];
                }
            }

            const col_idx = model._config.group_by.length > 0 ? undefined : 0;

            const { row, column_names, config } = await getCellConfig(
                model,
                area.y0,
                col_idx,
            );

            let detail: PerspectiveSelectDetail;
            if (isDeselect) {
                if ((model._last_insert_configs?.length || 0) > 0) {
                    detail = new PerspectiveSelectDetail(
                        false,
                        row,
                        [],
                        model._last_insert_configs ?? [],
                        [],
                    );
                } else {
                    throw new Error("Suprious deselect");
                }

                model._last_insert_configs = undefined;
            } else {
                detail = new PerspectiveSelectDetail(
                    true,
                    row,
                    column_names,
                    model._last_insert_configs ?? [],
                    [config],
                );
                model._last_insert_configs = [config];
            }

            detail.panel = this.getAttribute("slot") ?? undefined;
            await regularTable.draw({ preserve_width: true });
            viewer.dispatchEvent(
                new CustomEvent<PerspectiveSelectDetail>(
                    "perspective-global-filter",
                    {
                        bubbles: true,
                        composed: true,
                        detail,
                    },
                ),
            );
        };

        install_command_listeners(this, this.regular_table);
        addAreaMouseSelection(this, this.regular_table, {
            className: "psp-select-region",
            onSelect,
        });

        add_touch_gestures(this, this.regular_table);

        // Create shared state map for focus tracking
        const selected_position_map: SelectedPositionMap = new WeakMap();

        this.regular_table.addStyleListener(
            createConsolidatedStyleListener(
                this,
                this.model,
                this.regular_table,
                viewer,
                selected_position_map,
            ),
        );

        this.regular_table.addEventListener(
            "click",
            createClickListener(this.regular_table),
        );

        // User event click
        this.regular_table.addEventListener(
            "click",
            createDispatchClickListener(
                this.model,
                this.regular_table,
                viewer,
                this,
            ),
        );

        // tree collapse, expand, edit button headers
        this.regular_table.addEventListener(
            "mousedown",
            createMousedownListener(this.model, this.regular_table, viewer),
        );

        this.regular_table.addEventListener(
            "dblclick",
            createDblclickListener(this.model, this.regular_table, viewer),
        );

        // Editing event handlers
        this.regular_table.addEventListener(
            "click",
            createEditClickListener(this.model, this.regular_table, viewer),
        );

        this.regular_table.addEventListener(
            "pointerdown",
            createEditPointerdownListener(
                this.model,
                this.regular_table,
                viewer,
            ),
        );

        this.regular_table.addEventListener(
            "focusin",
            createFocusinListener(
                this.model,
                this.regular_table,
                viewer,
                selected_position_map,
            ),
        );

        this.regular_table.addEventListener(
            "focusout",
            createFocusoutListener(
                this.model,
                this.regular_table,
                viewer,
                selected_position_map,
            ),
        );

        this.regular_table.addEventListener(
            "keydown",
            createKeydownListener(
                this.model,
                this.regular_table,
                viewer,
                selected_position_map,
            ),
        );

        // viewer event listeners
        viewer.addEventListener(
            "perspective-toggle-column-settings",
            (event: Event) => {
                const toggleEvent = event as ToggleColumnSettingsEvent;
                if (!this.isConnected) {
                    return;
                }

                const active = toggleEvent.detail.open && event.target === this;
                const column = active
                    ? (toggleEvent.detail.column_name ?? undefined)
                    : undefined;
                style_selected_column(
                    this.model!,
                    this.regular_table,
                    viewer,
                    column,
                );
                this.model!._column_settings_selected_column = column;
            },
        );

        this._initialized = true;
    } else {
        await createModel.call(
            this,
            this.regular_table,
            table,
            view,
            this.model,
        );
    }
}
