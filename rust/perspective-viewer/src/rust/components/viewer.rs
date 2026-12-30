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

//! The root `<perspective-viewer>` component: state, lifecycle, and the
//! message dispatch table. Handler bodies live in the domain modules —
//! [`panels`] (workspace panel lifecycle + active targeting), [`settings`]
//! (settings sidebar + divider presize pump), [`filters`] (master/detail
//! cross-filter), [`snapshots`] (value-semantic props plumbing) — with engine
//! wiring in [`wiring`] and the view in [`render`]. (The panel context menu +
//! pickers + maximize live in `MainPanel`/`PanelMenu`, which own the layout
//! element.)

mod column_settings;
mod dividers;
mod filters;
mod link;
mod listeners;
mod msg;
mod panels;
mod render;
mod settings;
mod wiring;
mod workspace_drawer;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use futures::channel::oneshot::Sender;
use perspective_js::utils::*;
use perspective_ui::{Root as ViewRoot, Scope, after_commit, mount};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use self::link::Host;
pub use self::link::Link;
use self::listeners::*;
use self::render::{Model, root_view};
use self::settings::SettingsGeometry;
use self::wiring::*;
use self::workspace_drawer::WorkspaceDrawer;
use crate::presentation::{Presentation, PresentationPropsStore};
use crate::renderer::*;
use crate::session::*;
use crate::tasks::*;
use crate::ui::{FontLoaderProps, FontLoaderStatus};
use crate::utils::*;
use crate::workspace::{PanelId, Workspace};

#[derive(Clone)]
pub struct PerspectiveViewerProps {
    /// The light DOM element this component will render to.
    pub elem: web_sys::HtmlElement,

    /// State
    pub presentation: Presentation,

    /// The multi-panel model — the source of truth for engine state. The
    /// component derives the active panel's `Session`/`Renderer` via
    /// `workspace.active_*()` (see `create`), and renders a cell per panel.
    pub workspace: Workspace,

    /// The `<regular-layout>` element the panels are arranged in.
    pub layout: web_sys::HtmlElement,
}

/// The properties and the link a handler is given.
#[derive(Clone)]
struct Context {
    props: PerspectiveViewerProps,
    link: Link,
}

impl Context {
    fn props(&self) -> &PerspectiveViewerProps {
        &self.props
    }

    fn link(&self) -> &Link {
        &self.link
    }
}

pub struct PerspectiveViewer {
    _subscriptions: Vec<Subscription>,

    /// The workspace drawer's open/pinned state and geometry.
    workspace_drawer: WorkspaceDrawer,

    /// The capabilities the workspace drawer's JSON tab saves and restores
    /// through.
    host: WorkspaceHost,

    /// The engines the settings panel and the status bar are bound to: the
    /// active panel's as of the last time the root was told to follow it,
    /// so that a `restoreWorkspace` which swaps panels is not shown part
    /// way. The detached empty engines where there is no panel.
    shown_session: Session,
    shown_renderer: Renderer,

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

    /// `removePanel()` completions awaiting their panel's `on_panel_closed`
    /// (the deferred eject — see `on_close_panel`).
    pending_closes: HashMap<PanelId, Completion>,

    /// Value-cached registry plugin names for the empty-stage plugin
    /// selector (see `render::registry_plugin_names`).
    registry_plugins: std::cell::RefCell<PtrEqRc<Vec<String>>>,

    /// The settings sidebar's geometry state (pane/drawer width overrides,
    /// divider presize pump, open-state deltas cache) — see
    /// [`settings::SettingsGeometry`].
    settings_geometry: SettingsGeometry,

    /// Window listeners that toggle the `.shift-active` class on the host
    /// element while the Shift key is held, making Shift-modified affordances
    /// (e.g. inactive column add, active column remove, status-bar reset)
    /// visually discoverable. Stored so the closures outlive `create`.
    _shift_listeners: ShiftListeners,

    /// `perspective-global-filter` + `perspective-click` listeners on the host
    /// (master/detail). Both route a master panel's selection state to
    /// `on_master_contribution`. Kept alive here, attached once in `rendered`.
    _global_filter_listener: Closure<dyn FnMut(web_sys::Event)>,
    _master_click_listener: Closure<dyn FnMut(web_sys::Event)>,
    master_listeners_attached: bool,
}

impl PerspectiveViewer {
    fn create(ctx: &Context) -> Self {
        let elem = ctx.props().elem.clone();
        let fonts = FontLoaderProps::new(&elem, ctx.link().callback(|link, ()| link.redraw()));
        let empty_session = Session::new();
        let empty_renderer = Renderer::new(&elem);
        let subscriptions = create_shared_subscriptions(ctx);
        empty_session.publish();
        empty_renderer.publish();
        let shown_session = ctx
            .props()
            .workspace
            .active_session()
            .unwrap_or_else(|| empty_session.clone());

        let shown_renderer = ctx
            .props()
            .workspace
            .active_renderer()
            .unwrap_or_else(|| empty_renderer.clone());

        ctx.props().workspace.publish();
        let presentation = &ctx.props().presentation;
        presentation
            .store()
            .swap(presentation.to_props(PtrEqRc::new(vec![])));
        let on_close_column_settings = ctx
            .link()
            .callback(|link, _| link.open_column_settings(None, None, None, false));

        // Kick off an initial async theme fetch so that `available_themes` is
        // populated even if `theme_config_updated` fires before the PubSub
        // subscription is registered.
        {
            let presentation = ctx.props().presentation.clone();
            ApiFuture::spawn(async move {
                let themes = presentation.get_available_themes().await?;
                presentation.store().swap(presentation.to_props(themes));
                Ok(())
            });
        }

        let host = WorkspaceHost {
            elem: elem.clone(),
            presentation: ctx.props().presentation.clone(),
            workspace: ctx.props().workspace.clone(),
            layout: ctx.props().layout.clone(),
            link: ctx.link().clone(),
        };

        let shift_listeners = install_shift_listeners(elem);
        let global_filter_listener = listeners::global_filter_listener(ctx);
        let master_click_listener = listeners::master_click_listener(ctx);

        Self {
            _subscriptions: subscriptions,
            _global_filter_listener: global_filter_listener,
            _master_click_listener: master_click_listener,
            master_listeners_attached: false,
            workspace_drawer: Default::default(),
            host,
            shown_session,
            shown_renderer,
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
            registry_plugins: std::cell::RefCell::new(PtrEqRc::new(vec![])),
            settings_geometry: Default::default(),
            _shift_listeners: shift_listeners,
        }
    }

    /// The session the settings panel and the status bar are bound to.
    fn active_session(&self) -> Session {
        self.shown_session.clone()
    }

    /// The renderer the settings panel and the status bar are bound to.
    fn active_renderer(&self) -> Renderer {
        self.shown_renderer.clone()
    }

    fn on_reset(&mut self, ctx: &Context, all: bool, completion: Option<Completion>) -> bool {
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
    }

    fn on_reset_panel(
        &mut self,
        ctx: &Context,
        id: Option<String>,
        all: bool,
        sender: Option<Completion>,
    ) -> bool {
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
    }

    /// On rendered call notify_resize().  This also triggers any registered
    /// async callbacks to the Custom Element API.
    fn rendered(&mut self, ctx: &Context) {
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
}

impl PerspectiveViewer {
    /// Mount the view under `root`, and give what unmounts it and what runs
    /// its handlers.
    pub fn mount(root: &web_sys::Element, props: PerspectiveViewerProps) -> (ViewRoot, Link) {
        let sender: Rc<RefCell<Option<Link>>> = Rc::default();
        crate::components::style::StyleSurface::Viewer
            .static_sheet()
            .adopt(root);
        let mounted = mount(root, {
            let sender = sender.clone();
            move || {
                let scope = Scope::current();
                let host = Host::new(props);
                let link = Link::new(&host);
                let ctx = Context {
                    props: host.props.clone(),
                    link: link.clone(),
                };

                let this = PerspectiveViewer::create(&ctx);
                *host.state.borrow_mut() = Some(this);
                link.start();
                after_commit({
                    let link = link.clone();
                    move || link.rendered()
                });

                let shown = scope.memo({
                    let host = host.clone();
                    let ctx = ctx.clone();
                    move || {
                        let handled = host.handled.get();
                        match host.state.try_borrow() {
                            Ok(state) => match state.as_ref() {
                                Some(this) => this.shown(&ctx),
                                None => (*handled).clone(),
                            },
                            Err(_) => (*handled).clone(),
                        }
                    }
                });

                scope.effect({
                    let host = host.clone();
                    let ctx = ctx.clone();
                    let link = link.clone();
                    let seen: RefCell<Option<(Session, Rc<SessionProps>)>> = RefCell::default();
                    move || {
                        host.handled.get();
                        let Ok(mut state) = host.state.try_borrow_mut() else {
                            return;
                        };

                        let Some(this) = state.as_mut() else {
                            return;
                        };

                        let active = this.active_session();
                        let session = active.store().get();
                        this.active_renderer().store().get();
                        ctx.props().presentation.store().get();
                        ctx.props().presentation.dragdrop().get();
                        ctx.props().workspace.store().get();
                        let previous = seen.replace(Some((active.clone(), session.clone())));
                        let Some((seen_active, previous)) = previous else {
                            return;
                        };

                        if seen_active == active && *previous != *session {
                            this.on_session_changed(&ctx, &previous);
                        }

                        let link = link.clone();
                        after_commit(move || link.rendered());
                    }
                });

                scope.effect({
                    let presentation = ctx.props().presentation.clone();
                    let workspace = ctx.props().workspace.clone();
                    let is_built = Cell::new(false);
                    move || {
                        presentation.store().workspace_theme();
                        if is_built.replace(true) {
                            let workspace = workspace.clone();
                            after_commit(move || restyle_followers(&workspace));
                        }
                    }
                });

                scope.on_cleanup(move || drop(host));
                *sender.borrow_mut() = Some(link.clone());
                root_view(Model::new(&shown), link)
            }
        });

        let link = sender.borrow_mut().take().unwrap();
        (mounted, link)
    }
}
