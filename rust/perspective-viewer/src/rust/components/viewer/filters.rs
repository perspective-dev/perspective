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

//! Master/detail cross-filtering handlers. The filter set itself is OWNED BY
//! THE [`Workspace`] model (fed by master-panel selections via the
//! `perspective-global-filter` listener in [`super::wiring`], surfaced as
//! chips in the `StatusBar`); these handlers mutate it and run the
//! [`apply_global_filters`] task. Re-renders flow through the workspace's
//! `filters_changed` PubSub → `UpdateGlobalFilters` snapshot refresh.
//!
//! [`Workspace`]: crate::workspace::Workspace

use yew::prelude::*;

use super::PerspectiveViewer;
use super::msg::MasterSelection;
use crate::session::OverlayClause;
use crate::tasks::*;
use crate::workspace::PanelId;

impl PerspectiveViewer {
    pub(super) fn on_toggle_master(&mut self, ctx: &Context<Self>, id: String) -> bool {
        let id = PanelId::from(id);
        let is_master = ctx.props().workspace.toggle_master(&id);
        if let Some(panel) = ctx.props().workspace.panel(&id) {
            redeliver_plugin_config(&panel.session, &panel.renderer);
        }

        // Demoting a master back to detail retracts (only) its own
        // contribution — other masters' clauses and any restored bucket
        // survive. Promotion needs no filter mutation: the re-stamp below
        // grants the new master immunity (and details keep filtering).
        if !is_master {
            ctx.props().workspace.clear_contribution(&id);
        }
        apply_global_filters(&ctx.props().workspace);
        // Re-render regardless of a filter change — the context menu's
        // "Master"/"Detail" label reads the toggled state.
        true
    }

    pub(super) fn on_master_contribution(
        &mut self,
        ctx: &Context<Self>,
        panel_id: String,
        selection: Option<MasterSelection>,
    ) -> bool {
        // A master's selection state REPLACES its per-panel contribution to
        // the element-level global filter set (`None` = deselected = clears
        // it) — then surfaces in the bar and applies to the details. The
        // re-render arrives via `filters_changed` → `UpdateGlobalFilters`.
        // Contributions are keyed by the ORIGINATING panel, so removing them
        // from the bar can clear its selection state. Non-master events
        // (plain detail-panel selections/clicks) don't broadcast.
        let workspace = &ctx.props().workspace;
        let id = PanelId::from(panel_id);
        if !workspace.is_master(&id) {
            return false;
        }

        let filters = match selection {
            None => Vec::new(),
            Some(selection) => {
                // Broadcast only the selection-DERIVED clauses: the event's
                // filters embed the master's own stored `filter` field (a
                // select detail's configs extend the panel config), which
                // must not leak into the details — subtract it. (Live `Ref`
                // guard — scope it to this statement.)
                let mut own = workspace
                    .panel(&id)
                    .map(|p| p.session.get_view_config().filter.clone())
                    .unwrap_or_default();

                let derived = selection
                    .filters
                    .into_iter()
                    .filter(|x| match own.iter().position(|y| x == y) {
                        Some(idx) => {
                            own.swap_remove(idx);
                            false
                        },
                        None => true,
                    })
                    .collect::<Vec<_>>();

                if !derived.is_empty() {
                    derived
                } else {
                    // Nothing derivable from the event's configs — fall back
                    // to the clicked-cell clause if the detail carried one.
                    match selection.cell_fallback {
                        Some(x) => vec![x],
                        None if selection.clear_if_underivable => Vec::new(),
                        None => return false,
                    }
                }
            },
        };

        let metadata = workspace.panel(&id).map(|p| p.session.metadata());
        let clauses = filters
            .into_iter()
            .map(|filter| OverlayClause {
                column_type: metadata
                    .as_ref()
                    .and_then(|m| m.get_column_table_type(filter.column())),
                filter,
            })
            .collect();

        workspace.set_contribution(&id, clauses);
        apply_global_filters(workspace);
        false
    }

    pub(super) fn on_remove_global_filter(&mut self, ctx: &Context<Self>, index: usize) -> bool {
        let workspace = &ctx.props().workspace;
        let origins = workspace.remove_global_filter(index);
        apply_global_filters(workspace);
        // The chip's clause is gone — the master selection(s) that produced
        // it must not stay highlighted, implying a filter that no longer
        // exists. (Restored/unattributed clauses have no origin — no-op.)
        clear_master_selections(workspace, origins);
        false
    }
}
