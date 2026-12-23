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
    PRIVATE_PLUGIN_SYMBOL,
    reconcile_column_widths,
    width_config_delta,
} from "../model/index.ts";
import { activate } from "../plugin/activate.ts";
import { restore, sync_wrap_lines } from "../plugin/restore.ts";
import { save } from "../plugin/save.ts";
import { hit_test } from "../plugin/hit_test.ts";
import { command_scopes_changed } from "../commands.ts";
import { draw } from "../plugin/draw.ts";
import column_config_schema from "../plugin/column_config_schema.ts";
import plugin_config_schema from "../plugin/plugin_config_schema.ts";
import datagridStyles from "../../../dist/css/perspective-viewer-datagrid.css";
import { plugin_utils } from "../plugin_utils.ts";

import type { ColumnWindow, View, ViewWindow } from "@perspective-dev/client";
import type {
    ColumnConfigSchema,
    HTMLPerspectiveViewerElement,
    IPerspectiveViewerPlugin,
    PerspectiveHitTest,
    PluginStaticConfig,
} from "@perspective-dev/viewer";
import type {
    CommandColumn,
    DatagridModel,
    DatagridToolbarElement,
    EditMode,
    DatagridPluginConfig,
    ColumnsConfig,
    ResolvedColumnsConfig,
    Align,
    ColumnRole,
} from "../types.ts";
import { RegularTableElement } from "regular-table/components";
import { INTERNAL_REGISTRY } from "../internal_registry.ts";
import type { CellScalar } from "regular-table/dist/esm/types.js";

/**
 * The custom element class for this plugin.  The interface methods for this
 */
export class HTMLPerspectiveViewerDatagridPluginElement
    extends HTMLElement
    implements IPerspectiveViewerPlugin
{
    private static _sheet: CSSStyleSheet | undefined;

    regular_table: RegularTableElement;
    model?: DatagridModel;
    _toolbar?: DatagridToolbarElement;
    _edit_button?: HTMLElement;
    _scroll_lock?: HTMLElement;
    _is_scroll_lock: boolean;
    _edit_mode: EditMode;
    _edit_mode_locked?: boolean;
    _font_family?: string;
    _font_size?: number;
    _bold: boolean = false;
    _italic: boolean = false;
    _word_wrap: boolean = false;
    _column_menus: boolean = false;
    _command_column: CommandColumn = "left";
    _command_cells: boolean = true;
    _align?: Align;
    _row_height?: number;
    _zebra_rows: number = 0;
    _zebra_color?: string;
    _column_overrides: Map<string, number> = new Map();
    _initialized?: boolean;
    _reset_scroll_top?: boolean;
    _reset_scroll_left?: boolean;
    _reset_column_size?: boolean;
    _columns_config: ColumnsConfig = {};

    /**
     * Reconcile the last fetched window at gesture end and echo the columns
     * whose override changed.
     */
    private _persist_column_sizes = (): void => {
        const model = this.model;
        if (!model || model._config.split_by?.length > 0) {
            return;
        }

        const window = model._last_window;
        reconcile_column_widths(
            model,
            this.regular_table,
            window?.start_col ?? 0,
            window?.end_col ?? 0,
        );

        if (model._unpersisted_widths.size === 0) {
            return;
        }

        const columns_config = width_config_delta(
            this,
            model._unpersisted_widths,
        );

        model._unpersisted_widths.clear();
        const viewer = this.parentElement as HTMLPerspectiveViewerElement;
        void viewer?.restore?.(
            { columns_config: JSON.parse(JSON.stringify(columns_config)) },
            { panel: model._panel },
        );
    };

    private _on_column_resize = (event: MouseEvent): void => {
        const is_resize = event.composedPath().some((target) => {
            return (
                target instanceof HTMLElement &&
                target.classList.contains("rt-column-resize")
            );
        });

        if (is_resize) {
            document.addEventListener("mouseup", this._persist_column_sizes, {
                once: true,
            });
        }
    };

    constructor() {
        super();
        this.regular_table = document.createElement("regular-table", {
            customElementRegistry: INTERNAL_REGISTRY,
        }) as RegularTableElement;
        this.regular_table.part = "regular-table";
        this._is_scroll_lock = false;
        this._edit_mode = "READ_ONLY";
        const Elem = HTMLPerspectiveViewerDatagridPluginElement;
        if (!Elem._sheet) {
            Elem._sheet = new CSSStyleSheet();
            Elem._sheet.replaceSync(
                plugin_utils().cell_style.css + datagridStyles,
            );
        }

        const shadow = this.attachShadow({
            mode: "open",
            customElementRegistry: INTERNAL_REGISTRY,
        });

        shadow.adoptedStyleSheets.push(Elem._sheet);
    }

    connectedCallback(): void {
        this.regular_table.addEventListener(
            "mousedown",
            this._on_column_resize,
            { capture: true },
        );

        if (!this._toolbar) {
            this._toolbar = document.createElement(
                "perspective-viewer-datagrid-toolbar",
                {
                    customElementRegistry:
                        this.customElementRegistry ?? undefined,
                },
            ) as DatagridToolbarElement;
        }

        if (this.parentElement) {
            this.insertAdjacentElement("afterend", this._toolbar);
        }
    }

    disconnectedCallback(): void {
        this.regular_table.removeEventListener(
            "mousedown",
            this._on_column_resize,
            { capture: true },
        );
        document.removeEventListener("mouseup", this._persist_column_sizes);
        this._toolbar?.parentElement?.removeChild?.(this._toolbar);
    }

    async activate(view: View): Promise<void> {
        return await activate.call(this, view);
    }

    get_static_config(): PluginStaticConfig {
        return {
            name: "Datagrid",
            category: "Basic",
            select_mode: "toggle",
            config_column_names: ["Columns"],

            // The datagrid's pivots are structural rather than spatial:
            // `group_by` nests rows into an expandable tree, `split_by`
            // repeats the column set once per split value.
            // group_by_role: "Row Groups",
            // split_by_role: "Column Groups",
            group_rollup_modes: ["rollup", "flat", "total"],
            split_rollup_modes: ["flat", "rollup"],
            // Higher priority than the chart plugins so the Datagrid is
            // loaded by default.
            priority: 1,
            can_render_column_styles: true,
            renders_text: true,
        };
    }

    plugin_config_schema(
        view_config?: Record<string, unknown>,
        current_value?: Record<string, unknown> | null,
    ): ColumnConfigSchema {
        return plugin_config_schema.call(this, view_config, current_value);
    }

    column_config_schema(
        type: string,
        group: string | undefined,
        column_name: string,
        current_value: Record<string, unknown> | null,
        viewer_config?: {
            group_by?: string[];
            split_by?: string[];
            group_rollup_mode?: string;
        },
        plugin_config?: Record<string, unknown> | null,
        role?: ColumnRole,
    ): ColumnConfigSchema {
        return column_config_schema.call(
            this,
            type as any,
            group,
            column_name,
            current_value,
            viewer_config,
            plugin_config,
            role,
        );
    }

    async draw(view: View): Promise<void> {
        return await draw.call(this, view);
    }

    async update(view: View): Promise<void> {
        if (this.model === undefined) {
            await this.draw(view);
            return;
        }

        if (command_scopes_changed(this)) {
            this.regular_table.resetAutoSize();
            this.model._projected.clear();
            this.model._command_blocks = undefined;
        }

        if (this.model._config.split_by?.length > 0) {
            const dimensions = await view.dimensions();
            this.model._num_rows = dimensions.num_view_rows;
            await this.regular_table.draw();
        } else {
            this.model._num_rows = await view.num_rows();
            await this.regular_table.draw();
        }
    }

    async render(view: View, viewport?: ViewWindow): Promise<string> {
        const [json, area] = await Promise.all([
            view.to_columns(viewport as any),
            view.column_paths(viewport as ColumnWindow) as Promise<
                (CellScalar | null)[][]
            >,
        ]);

        const utils = plugin_utils();
        const keys = Object.keys(json as Record<string, unknown[]>).filter(
            (x) => !utils.column_style.isMetaColumn(x),
        );

        const names = area[area.length - 1] ?? [];
        const nrows =
            viewport?.end_row !== undefined &&
            viewport?.end_row !== null &&
            viewport?.start_row !== undefined &&
            viewport?.start_row !== null
                ? viewport.end_row - viewport.start_row
                : await view.num_rows();

        const pluginConfig = (this.regular_table as any)[
            PRIVATE_PLUGIN_SYMBOL
        ] as ResolvedColumnsConfig | undefined;

        const formatters = keys.map((_, cidx) => {
            const name = String(names[cidx] ?? "");
            return utils.format.format_raw(
                this.model!._schema[name],
                pluginConfig?.[name] || {},
            );
        });

        const columns = keys.map(
            (key) => (json as Record<string, unknown[]>)[key],
        );

        const texts = formatters.map(
            (formatter, cidx) =>
                formatter &&
                formatter.format_strings(
                    new Float64Array(columns[cidx] as number[]),
                ),
        );

        let out = "";
        for (let ridx = 0; ridx < nrows; ridx++) {
            for (let cidx = 0; cidx < keys.length; cidx++) {
                const col = columns[cidx];
                const formatter = formatters[cidx];
                if (formatter && ridx < col.length) {
                    out += texts[cidx]![ridx] + "\t";
                } else if (formatter) {
                    out += formatter.format(col[ridx] as number) + "\t";
                } else {
                    out += col[ridx] + "\t";
                }
            }

            out += "\n";
        }

        return out.trim();
    }

    async resize(_view: View): Promise<void> {
        if (!this.isConnected || this.offsetParent == null) {
            return;
        }

        if (this._initialized) {
            await this.regular_table.draw();
        }
    }

    /**
     * Host presize protocol: stage a render for the TARGET element box
     * `(width, height)` — the box the host's pending layout commit will
     * produce — via `regular-table`'s `predraw()`, which runs the data
     * fetch and viewport calculation now without touching the visible
     * DOM. Resolves to the commit closure; the host invokes it in the
     * same task as the layout commit, landing geometry and cells in one
     * paint.
     *
     * The `predraw()` box is derived by delta: `regular-table` fills this
     * element with constant chrome, so the element's box delta IS the
     * table's. When column widths for the target viewport aren't yet
     * measured (first paint, post-`resetAutoSize`), `predraw()` draws
     * inline and the closure no-ops — the pre-staging behavior, degraded
     * not broken.
     */
    async presize(width: number, height: number): Promise<(() => void) | void> {
        if (
            !this.isConnected ||
            this.offsetParent == null ||
            !this._initialized
        ) {
            return;
        }

        const rect = this.getBoundingClientRect();
        return await this.regular_table.predraw(
            Math.max(0, this.regular_table.clientWidth + (width - rect.width)),
            Math.max(
                0,
                this.regular_table.clientHeight + (height - rect.height),
            ),
        );
    }

    async clear(): Promise<void> {
        this.regular_table.resetAutoSize();
        this.regular_table.clear();
    }

    save(): any {
        return save.call(this);
    }

    restore(token: DatagridPluginConfig, columns_config?: ColumnsConfig): void {
        return restore.call(this, token, columns_config ?? {});
    }

    async deselect(): Promise<void> {
        const model = this.model;
        if (!model?._selection_state) {
            return;
        }

        model._selection_state.selected_areas = [];
        model._selection_state.old_selected_areas = [];
        model._selection_state.potential_selection = undefined;
        model._selection_state.CURRENT_MOUSEDOWN_COORDINATES = {};
        model._selection_state.dirty = true;
        model._tree_selection_id = undefined;
        if (this._initialized) {
            await this.regular_table.draw({ preserve_width: true });
        }
    }

    async hit_test(
        x: number,
        y: number,
    ): Promise<PerspectiveHitTest | undefined> {
        return await hit_test.call(this, x, y);
    }

    restyle(): void {
        if (!this.model || !this.isConnected) {
            return;
        }

        Object.assign(
            this.model,
            plugin_utils().theme_style.readThemeStyle(this.regular_table),
        );
        sync_wrap_lines.call(this);
    }

    delete(): void {
        plugin_utils().format.free_formatters(
            (this.regular_table as any)[PRIVATE_PLUGIN_SYMBOL] ?? {},
        );

        this.disconnectedCallback();
        this._toolbar = undefined;
        if ((this.regular_table as any).table_model) {
            this.regular_table.resetAutoSize();
        }

        this.regular_table.clear();
    }
}
