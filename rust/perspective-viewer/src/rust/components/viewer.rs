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

//! The root `<perspective-viewer>` Yew component: state, lifecycle, and the
//! message dispatch table. Handler bodies live in the domain modules —
//! [`panels`] (workspace panel lifecycle + active targeting), [`settings`]
//! (settings sidebar + divider presize pump), [`filters`] (master/detail
//! cross-filter), [`snapshots`] (value-semantic props plumbing) — with engine
//! wiring in [`wiring`] and `view()` in [`render`]. (The panel context menu +
//! pickers + maximize live in `MainPanel`/`PanelMenu`, which own the layout
//! element.)

mod column_settings;
mod dividers;
mod filters;
mod listeners;
mod msg;
mod panels;
mod render;
mod settings;
mod snapshots;
mod wiring;
mod workspace_drawer;

use std::collections::HashMap;
use std::rc::Rc;

use futures::channel::oneshot::Sender;
use perspective_client::config::Filter;
use perspective_js::utils::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use yew::prelude::*;

use self::listeners::*;
pub use self::msg::PerspectiveViewerMsg;
use self::msg::PerspectiveViewerMsg::*;
use self::settings::SettingsGeometry;
use self::wiring::*;
use self::workspace_drawer::WorkspaceDrawer;
use crate::presentation::{Presentation, PresentationProps};
use crate::queries::{WorkspaceStatus, workspace_status};
use crate::renderer::{RendererProps, *};
use crate::session::{SessionProps, *};
use crate::tasks::*;
use crate::ui::{FontLoaderProps, FontLoaderStatus};
use crate::utils::*;
use crate::workspace::{PanelId, Workspace};

#[derive(Clone, Properties)]
pub struct PerspectiveViewerProps {
    /// The light DOM element this component will render to.
    pub elem: web_sys::HtmlElement,

    /// State
    pub presentation: Presentation,

    /// The multi-panel model — the source of truth for engine state. The
    /// component derives the active panel's `Session`/`Renderer` via
    /// `workspace.active_*()` (see `create`), and renders a cell per panel.
    pub workspace: Workspace,
}

impl PartialEq for PerspectiveViewerProps {
    fn eq(&self, _rhs: &Self) -> bool {
        false
    }
}

pub struct PerspectiveViewer {
    _subscriptions: Vec<Subscription>,

    /// Per-active-panel subscriptions; dropped + recreated on `SetActivePanel`.
    _active_subscriptions: Vec<Subscription>,

    /// One `title_changed` subscription per panel (all panels, not just
    /// active), so a title change on any panel re-renders the tab titles.
    /// Recreated when the panel set changes (`LayoutChanged`/`ClosePanel`).
    _title_subscriptions: Vec<Subscription>,

    /// One status subscription set per panel, recreated with
    /// `_title_subscriptions`.
    _status_subscriptions: Vec<Subscription>,

    /// Render snapshot of every panel's and `Client`'s status, assigned by
    /// `UpdateWorkspaceStatus`.
    workspace_status: WorkspaceStatus,

    /// The workspace drawer's open/pinned state and geometry.
    workspace_drawer: WorkspaceDrawer,

    /// The capabilities the workspace drawer's JSON tab saves and restores
    /// through.
    host: WorkspaceHost,

    /// The active panel's engine handles — what the settings panel + status bar
    /// bind to. Re-targeted on `SetActivePanel`. Fall back to
    /// `empty_session`/`empty_renderer` when the element has zero panels.
    active_session: Session,
    active_renderer: Renderer,

    /// Detached "empty" engine handles (never inserted into the `Workspace`,
    /// never mounted). Used as the `active_*` fallback when there are zero
    /// panels, so the settings/status chrome always has a `Session`+`Renderer`
    /// to bind to — and, being tableless, renders an inert empty state.
    empty_session: Session,
    empty_renderer: Renderer,
    debug_open: bool,
    fonts: FontLoaderProps,
    on_close_column_settings: Callback<()>,
    on_rendered: Vec<Sender<()>>,
    on_resize: Rc<PubSub<()>>,
    on_settings_panel_dimensions_reset: Rc<PubSub<()>>,
    settings_open: bool,

    /// `removePanel()` completions awaiting their panel's `PanelClosed`
    /// (the deferred eject — see `ClosePanel`).
    pending_closes: HashMap<PanelId, Completion>,

    /// Render snapshot of the `Workspace`-owned global filter set (see
    /// `Workspace::global_filters`); refreshed by `UpdateGlobalFilters` via
    /// the `filters_changed` subscription. The status-bar chips render from
    /// this when non-empty.
    global_filters: Vec<Filter>,

    /// Value-cached registry plugin names for the empty-stage plugin
    /// selector (see `render::registry_plugin_names`).
    registry_plugins: std::cell::RefCell<PtrEqRc<Vec<String>>>,

    /// The settings sidebar's geometry state (pane/drawer width overrides,
    /// divider presize pump, open-state deltas cache) — see
    /// [`settings::SettingsGeometry`].
    settings_geometry: SettingsGeometry,

    /// Value-semantic state snapshots (Step 4 scaffold).
    /// Populated by `UpdateSession` / `UpdateRenderer` / `UpdatePresentation` /
    /// `UpdateDragDrop` messages dispatched from async engine tasks.
    session_props: SessionProps,
    renderer_props: RendererProps,
    presentation_props: PresentationProps,
    dragdrop_props: crate::presentation::DragDropProps,

    /// Window listeners that toggle the `.shift-active` class on the host
    /// element while the Shift key is held, making Shift-modified affordances
    /// (e.g. inactive column add, active column remove, status-bar reset)
    /// visually discoverable. Stored so the closures outlive `create`.
    _shift_listeners: ShiftListeners,

    /// `perspective-global-filter` + `perspective-click` listeners on the host
    /// (master/detail). Both route a master panel's selection state to
    /// `MasterContribution`. Kept alive here, attached once in `rendered`.
    _global_filter_listener: Closure<dyn FnMut(web_sys::Event)>,
    _master_click_listener: Closure<dyn FnMut(web_sys::Event)>,
    master_listeners_attached: bool,
}

impl Component for PerspectiveViewer {
    type Message = PerspectiveViewerMsg;
    type Properties = PerspectiveViewerProps;

    fn create(ctx: &Context<Self>) -> Self {
        let elem = ctx.props().elem.clone();
        let fonts = FontLoaderProps::new(&elem, ctx.link().callback(|()| PreloadFontsUpdate));
        let empty_session = Session::new();
        let empty_renderer = Renderer::new(&elem);
        let active_session = ctx
            .props()
            .workspace
            .active_session()
            .unwrap_or_else(|| empty_session.clone());
        let active_renderer = ctx
            .props()
            .workspace
            .active_renderer()
            .unwrap_or_else(|| empty_renderer.clone());
        inject_shared_callbacks(ctx);
        inject_active_callbacks(ctx, &active_session, &active_renderer);
        let subscriptions = create_shared_subscriptions(ctx);
        let active_subscriptions =
            create_active_subscriptions(ctx, &active_session, &active_renderer);
        let session_props = active_session.to_props();
        let renderer_props = active_renderer.to_props();
        let presentation_props = ctx.props().presentation.to_props(PtrEqRc::new(vec![]));
        let on_close_column_settings = ctx.link().callback(|_| OpenColumnSettings {
            target: None,
            tab: None,
            sender: None,
            toggle: false,
        });

        // Kick off an initial async theme fetch so that `available_themes` is
        // populated even if `theme_config_updated` fires before the PubSub
        // subscription is registered.
        {
            let presentation = ctx.props().presentation.clone();
            let cb = ctx.link().callback(move |themes: PtrEqRc<Vec<String>>| {
                UpdatePresentation(Box::new(presentation.to_props(themes)))
            });

            let presentation = ctx.props().presentation.clone();
            ApiFuture::spawn(async move {
                let themes = presentation.get_available_themes().await?;
                cb.emit(themes);
                Ok(())
            });
        }

        let host = WorkspaceHost {
            elem: elem.clone(),
            presentation: ctx.props().presentation.clone(),
            workspace: ctx.props().workspace.clone(),
            dispatch: ctx.link().callback(|msg| msg),
        };

        let shift_listeners = install_shift_listeners(elem);
        let global_filter_listener = listeners::global_filter_listener(ctx);
        let master_click_listener = listeners::master_click_listener(ctx);

        Self {
            _subscriptions: subscriptions,
            _global_filter_listener: global_filter_listener,
            _master_click_listener: master_click_listener,
            master_listeners_attached: false,
            _active_subscriptions: active_subscriptions,
            _title_subscriptions: subscribe_panel_titles(ctx),
            _status_subscriptions: subscribe_panel_status(ctx),
            workspace_status: workspace_status(&ctx.props().workspace),
            workspace_drawer: Default::default(),
            host,
            active_session,
            active_renderer,
            empty_session,
            empty_renderer,
            debug_open: false,
            fonts,
            on_close_column_settings,
            on_rendered: Vec::new(),
            on_resize: Default::default(),
            on_settings_panel_dimensions_reset: Default::default(),
            settings_open: false,
            pending_closes: HashMap::new(),
            global_filters: Vec::new(),
            registry_plugins: std::cell::RefCell::new(PtrEqRc::new(vec![])),
            settings_geometry: Default::default(),
            session_props,
            renderer_props,
            presentation_props,
            dragdrop_props: Default::default(),
            _shift_listeners: shift_listeners,
        }
    }

    /// The protocol dispatch table: every arm is a one-line call into a domain
    /// module (see the module doc). Trivial self-describing arms stay inline.
    fn update(&mut self, ctx: &Context<Self>, msg: Self::Message) -> bool {
        match msg {
            PreloadFontsUpdate => true,
            TitlesChanged => true,
            Resize => {
                self.on_resize.emit(());
                false
            },
            Reset(all, completion) => {
                // Element-level reset (symmetric with `save`, which fans out
                // over all panels): drop the element-level global-filter SET
                // first — otherwise a detail panel re-applies it right after
                // the reset — then reset EVERY panel. Master/detail ROLES are
                // layout state (like the panel arrangement), not panel
                // config, so they survive. The `Completion`
                // resolves only after ALL panels' reset runs complete
                // (invariant I6 — previously it rode the active panel only,
                // and the other panels' runs were unowned). An "all" reset
                // FIRST purges the element's derived state (releasing any
                // derived-bound panel to its root table), so the per-panel
                // resets run against the surviving base bindings.
                let workspace = ctx.props().workspace.clone();
                let presentation = ctx.props().presentation.clone();
                let origins = workspace.clear_global_filters();
                clear_master_selections(&workspace, origins);
                let effect = workspace.effects().guard();
                let run = async move {
                    let _effect = effect;
                    if all {
                        crate::tasks::purge_derived(&workspace, &presentation).await?;
                    }

                    let mut tasks = Vec::new();
                    for (id, panel) in workspace
                        .panel_ids()
                        .into_iter()
                        .filter_map(|id| workspace.panel(&id).map(|p| (id, p)))
                    {
                        let _ = id;
                        drop(broadcast_overlay(&workspace, &panel));
                        tasks.push(reset_all(
                            &panel.session,
                            &panel.renderer,
                            &presentation,
                            all,
                        ));
                    }

                    futures::future::join_all(tasks)
                        .await
                        .into_iter()
                        .collect::<ApiResult<Vec<_>>>()?;
                    Ok(())
                };

                match completion {
                    Some(completion) => completion.resolve_after(run),
                    None => spawn_owned("reset", run),
                }

                false
            },
            ResetPanel(id, all, sender) => {
                // Panel-scoped reset (toolbar / context menu / `resetPanel()`
                // API): reset ONLY the target panel's config. The
                // element-level cross-filter overlay is workspace state, not
                // panel config, so it's deliberately left in place — the
                // rebuilt view re-applies it via `effective_view_config`,
                // keeping a detail panel consistent with the rest of the
                // workspace. A dangling id no-ops (dropping `sender` rejects
                // the API promise). An "all" reset FIRST purges the
                // element's derived state (releasing every derived-bound
                // panel to its root table) — "all" means the same thing from
                // the status bar gesture and the `resetPanel()` API.
                let id = id.map(crate::workspace::PanelId::from);
                if let Some(panel) = ctx.props().workspace.panel_or_active(id.as_ref()) {
                    let workspace = ctx.props().workspace.clone();
                    let presentation = ctx.props().presentation.clone();
                    let effect = workspace.effects().guard();
                    let run = async move {
                        let _effect = effect;
                        if all {
                            crate::tasks::purge_derived(&workspace, &presentation).await?;
                        }

                        reset_all(&panel.session, &panel.renderer, &presentation, all).await
                    };

                    match sender {
                        Some(completion) => completion.resolve_after(run),
                        None => spawn_owned("reset-panel", run),
                    }
                }

                false
            },

            // Panel lifecycle (`panels.rs`)
            LayoutChanged => self.on_layout_changed(ctx),
            SetActivePanel(id, completion) => self.on_set_active_panel(ctx, id, completion),
            ClosePanel(id, completion) => self.on_close_panel(ctx, id, completion),
            PanelClosed(id) => self.on_panel_closed(ctx, id),
            CommitWorkspaceRestore(id) => self.on_commit_workspace_restore(ctx, id),
            DuplicatePanel(id) => self.on_duplicate_panel(ctx, id),
            DerivePanel(id) => self.on_derive_panel(ctx, id),
            NewPanel(id) => self.on_new_panel(ctx, id),
            NewPanelFrom { client, table } => self.on_new_panel_from(ctx, client, table),

            // Master/detail cross-filter (`filters.rs`)
            ToggleMaster(id) => self.on_toggle_master(ctx, id),
            MasterContribution(panel, selection) => {
                self.on_master_contribution(ctx, panel, selection)
            },
            RemoveGlobalFilter(index) => self.on_remove_global_filter(ctx, index),
            ClearGlobalFilters => self.on_clear_global_filters(ctx),

            // Settings sidebar + divider pump + column settings (`settings.rs`)
            ToggleSettingsInit(update, announce, resolve) => {
                self.on_toggle_settings_init(ctx, update, announce, resolve)
            },
            ToggleSettingsComplete(update, column, resolve) => {
                self.on_toggle_settings_complete(ctx, update, column, resolve)
            },
            DividerMove(divider, target) => self.on_divider_move(ctx, divider, target),
            DividerPump(divider) => self.on_divider_pump(ctx, divider),
            DividerCommit(divider, target) => self.on_divider_commit(ctx, divider, target),
            DividerFinish(divider) => self.on_divider_finish(ctx, divider),
            SettingsPanelTabChanged(tab) => self.on_settings_panel_tab_changed(tab),
            SettingsPanelAutoWidth(w) => self.on_settings_panel_auto_width(ctx, w),
            OpenColumnSettings {
                target,
                tab,
                sender,
                toggle,
            } => self.on_open_column_settings(ctx, target, tab, sender, toggle),
            OpenSettingsWithColumn(target) => self.on_open_settings_with_column(ctx, target),
            ColumnSettingsPanelAutoWidth(w) => self.on_column_settings_panel_auto_width(ctx, w),
            ToggleColumnSettingsPin => self.on_toggle_column_settings_pin(ctx),
            ToggleColumnSettingsPinComplete(resolve) => {
                self.on_toggle_column_settings_pin_complete(resolve)
            },
            ColumnSettingsTabChanged(tab) => self.on_column_settings_tab_changed(ctx, tab),
            ToggleDebug => self.on_toggle_debug(ctx),

            // Workspace drawer (`workspace_drawer.rs`)
            ToggleWorkspaceDrawer(force, resolve) => {
                self.on_toggle_workspace_drawer(ctx, force, resolve)
            },
            ToggleWorkspaceDrawerPin => self.on_toggle_workspace_drawer_pin(ctx),
            WorkspaceDrawerCommit(resolve, waiters) => {
                self.on_workspace_drawer_commit(ctx, resolve, waiters)
            },
            WorkspaceTabChanged(tab) => self.on_workspace_tab_changed(tab),
            StatusIndicatorClicked => self.on_status_indicator_clicked(ctx),

            // Value-semantic snapshot plumbing (`snapshots.rs`)
            UpdateSession(props) => self.on_update_session(ctx, *props),
            UpdateSessionStats(stats, has_table) => self.on_update_session_stats(stats, has_table),
            UpdateGlobalFilters => self.on_update_global_filters(ctx),
            UpdateRenderer(props) => self.on_update_renderer(*props),
            UpdatePresentation(props) => self.on_update_presentation(ctx, *props),
            UpdateTheme(props) => {
                self.on_update_presentation(ctx, *props);
                true
            },
            UpdateSettingsOpen(open) => self.on_update_settings_open(open),
            UpdateIsWorkspace(is_workspace) => self.on_update_is_workspace(is_workspace),
            UpdateColumnSettings(ocs) => self.on_update_column_settings(ctx, *ocs),
            UpdateColumnSettingsCommit(resolve) => self.on_update_column_settings_commit(resolve),
            UpdateDragDrop(props) => self.on_update_dragdrop(*props),
            UpdateWorkspaceStatus => self.on_update_workspace_status(ctx),
        }
    }

    /// This top-level component is mounted to the Custom Element, so it has no
    /// API to provide props - but for sanity if needed, just return true on
    /// change.
    fn changed(&mut self, _ctx: &Context<Self>, _old: &Self::Properties) -> bool {
        true
    }

    /// On rendered call notify_resize().  This also triggers any registered
    /// async callbacks to the Custom Element API.
    fn rendered(&mut self, ctx: &Context<Self>, _first_render: bool) {
        // Attach the master/detail selection listeners once (the host element
        // is stable for this component's lifetime).
        if !self.master_listeners_attached {
            let _ = ctx.props().elem.add_event_listener_with_callback(
                "perspective-global-filter",
                self._global_filter_listener.as_ref().unchecked_ref(),
            );
            let _ = ctx.props().elem.add_event_listener_with_callback(
                "perspective-click",
                self._master_click_listener.as_ref().unchecked_ref(),
            );
            self.master_listeners_attached = true;
        }

        if !self.on_rendered.is_empty()
            && matches!(self.fonts.get_status(), FontLoaderStatus::Finished)
        {
            for resolve in self.on_rendered.drain(..) {
                if resolve.send(()).is_err() {
                    tracing::warn!("Orphan render");
                }
            }
        }
    }

    fn view(&self, ctx: &Context<Self>) -> Html {
        self.render(ctx)
    }

    fn destroy(&mut self, _ctx: &Context<Self>) {}
}
