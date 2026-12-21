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

//! Value-semantic snapshot plumbing: the mechanical `Update*` handlers that
//! copy fresh engine-state snapshots (dispatched by the [`super::wiring`]
//! subscriptions/callbacks) into the engine-hosted stores, re-rendering only
//! on an actual change.

use futures::channel::oneshot::channel;
use perspective_js::utils::ApiFuture;
use yew::prelude::*;

use super::PerspectiveViewer;
use crate::presentation::{DragDropProps, PresentationProps, PresentationPropsStore};
use crate::renderer::RendererProps;
use crate::session::{SessionProps, TableLoadState};
use crate::tasks::{resize_visible_panels, restyle_followers};

impl PerspectiveViewer {
    pub(super) fn refresh_session_snapshot(&mut self, ctx: &Context<Self>) {
        let props = self.active_session.to_props();
        if props != *self.active_session.store().peek() {
            self.on_update_session(ctx, props);
        }
    }

    pub(super) fn on_update_session(&mut self, ctx: &Context<Self>, props: SessionProps) -> bool {
        let changed = props != *self.active_session.store().peek();
        let shown = ctx.props().presentation.store().peek();
        let was_mounted = self.is_column_settings_mounted(&shown.open_column_settings);
        self.active_session.store().swap(props);
        let now_mounted = self.is_column_settings_mounted(&shown.open_column_settings);
        if self.settings_geometry.column_settings_pinned
            && was_mounted != now_mounted
            && !self.settings_geometry.column_settings_commit_pending
        {
            let (notify, rendered) = channel::<()>();
            self.on_rendered.push(notify);
            let workspace = ctx.props().workspace.clone();
            ApiFuture::spawn(async move {
                rendered.await?;
                resize_visible_panels(&workspace).await;
                Ok(())
            });
        }

        changed
    }

    pub(super) fn on_update_session_stats(
        &mut self,
        has_table_cells: bool,
        has_table: Option<TableLoadState>,
    ) -> bool {
        let current = self.active_session.store().peek();
        let changed = has_table_cells != current.has_table_cells || has_table != current.has_table;
        if changed {
            self.active_session.store().swap(SessionProps {
                has_table_cells,
                has_table,
                ..(*current).clone()
            });
        }

        changed
    }

    pub(super) fn on_update_renderer(&mut self, props: RendererProps) -> bool {
        let changed = props != *self.active_renderer.store().peek();
        self.active_renderer.store().swap(props);
        changed
    }

    pub(super) fn on_update_presentation(
        &mut self,
        ctx: &Context<Self>,
        props: PresentationProps,
    ) -> bool {
        let current = ctx.props().presentation.store().peek();
        if current.workspace_theme != props.workspace_theme {
            restyle_followers(&ctx.props().workspace);
        }

        let changed = props != *current;
        ctx.props().presentation.store().swap(props);
        changed
    }

    pub(super) fn on_update_settings_open(&mut self, open: bool) -> bool {
        let store = self.host.presentation.store();
        let changed = open != store.peek().is_settings_open;
        store.set_is_settings_open(open);
        changed
    }

    pub(super) fn on_update_is_workspace(&mut self, is_workspace: bool) -> bool {
        let store = self.host.presentation.store();
        let changed = is_workspace != store.peek().is_workspace;
        store.set_is_workspace(is_workspace);
        changed
    }

    pub(super) fn on_update_dragdrop(&mut self, props: DragDropProps) -> bool {
        let store = self.host.presentation.dragdrop();
        let changed = props != *store.peek();
        store.swap(props);
        changed
    }

    pub(super) fn on_update_global_filters(&mut self, ctx: &Context<Self>) -> bool {
        let filters = ctx.props().workspace.global_filters();
        let changed = filters != self.global_filters;
        self.global_filters = filters;
        changed
    }

    pub(super) fn on_update_workspace_status(&mut self, ctx: &Context<Self>) -> bool {
        let status = crate::queries::workspace_status(&ctx.props().workspace);
        let changed = status != self.workspace_status;
        self.workspace_status = status;
        changed
    }
}
