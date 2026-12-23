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

//! `MainPanel`: the multi-panel layout host. Owns the `<regular-layout>`
//! element, the per-panel `<PanelTab>`s, the shared status bar, and the panel
//! context menu. The `Component` impl below is thin — its handlers live in the
//! submodules:
//!
//! - [`update`] — the small `MainPanelMsg` handlers (pointer, close detection,
//!   tab/active sync, context menu).
//! - [`presize`] — the `BeforeResize` pre-size-every-plugin algorithm.
//! - [`reconcile`] — the `rendered` layout reconcile + per-panel theme stamp.
//! - [`render`] — the `view` (status bar, cells, tabs, menu).

mod export_menus;
mod layout_frame;
mod panel_menu;
mod panel_tab;
mod presize;
mod reconcile;
mod render;
mod render_warning;
mod status_bar;
mod theme_menu;
mod update;

pub mod msg;

use std::collections::HashSet;
use std::rc::Rc;

use perspective_js::utils::JsValueSerdeExt;
use wasm_bindgen::prelude::*;
use yew::prelude::*;

use self::msg::{ChromeColumn, ChromeMenu, ChromeSurface, MainPanelMsg, MenuOrigin, MenuRequest};
pub(crate) use self::panel_tab::TAB_TAG as PANEL_TAB_TAG;
use crate::components::panel_command::PanelCommand;
use crate::js::RegularLayout;
use crate::presentation::{Presentation, PresentationProps};
use crate::queries::ResolvedCommands;
use crate::renderer::*;
use crate::session::{Session, SessionProps};
use crate::utils::{PtrEqRc, create_scoped_element, internal_registry};
use crate::workspace::{PanelId, Workspace};

#[derive(Clone, Properties)]
pub struct MainPanelProps {
    /// Toggle the settings sidebar open. Fired by a `PanelTab`'s open-settings
    /// button (after selecting + activating that panel) — the tabs are the
    /// only open-settings affordance.
    pub on_settings: Callback<()>,

    /// Reset callback forwarded from the root component.  Fired when the user
    /// clicks the reset button; `bool` is `true` for a full reset (expressions
    /// + column configs), `false` for config-only.
    pub on_reset: Callback<bool>,

    /// Fired with a panel id when its frame titlebar is pressed, to make it the
    /// active panel.
    pub on_activate_panel: Callback<String>,

    /// Fired with a panel id from a tab × (an app-initiated close): the root
    /// removes it from the model at once and parks its engines.
    pub on_close_panel: Callback<String>,

    /// Fired with a panel id once the `regular-layout` tree no longer holds
    /// it, so the root can eject the parked panel.
    pub on_panel_closed: Callback<String>,

    /// Fired with `(panel id, command)` when the panel context menu selects a
    /// command the root executes (New/Duplicate/Reset/ToggleMaster/Close).
    /// Maximize/Restore are handled HERE (this component owns the layout
    /// element), and Export/Copy end-to-end by
    /// [`PanelMenu`](self::panel_menu::PanelMenu) itself.
    pub on_panel_command: Callback<(String, PanelCommand)>,

    /// Snapshots threaded from root.  Read for `has_table`, `title` here in
    /// the panel itself; threaded wholesale to `StatusBar`/`StatusIndicator`.
    pub session_props: SessionProps,
    pub renderer_props: RendererProps,
    pub presentation_props: PresentationProps,

    /// Derived from root: `settings_open && (has_table_loaded || is_empty)`.
    pub is_settings_open: bool,

    /// The element is an EMPTY STAGE (zero panels, no pending `load()`), which
    /// switches the status bar to its empty-state chrome.
    pub is_empty: bool,

    /// Whether any `Client` is loaded (the status bar's "New" table menu).
    /// A value snapshot so client registration re-renders the status bar.
    pub has_clients: bool,

    /// The workspace's aggregate status, threaded to `StatusBar`. At zero
    /// panels this carries the element-level stage error.
    pub status: crate::queries::WorkspaceStatus,

    /// Whether the `StatusBar` renders the status indicator.
    pub show_status: bool,

    /// Whether the workspace panel is open, which keeps the `StatusBar` docked.
    pub is_workspace_open: bool,

    /// Fired when the status indicator is clicked.
    pub on_status_click: Callback<()>,

    /// Ids of every layout panel, in order; one `<regular-layout>` cell is
    /// rendered per id. Drives re-render when panels are added/removed.
    pub panel_ids: Vec<PanelId>,

    /// `(panel id, session title)` for every panel. Rendered into the
    /// `<regular-layout>` `style` as `--regular-layout-<id>--title` custom
    /// properties, which regular-layout's tabs display via `::before` content.
    pub panel_titles: Vec<(String, Option<String>)>,

    /// `(panel id, per-panel theme)` for every panel. A snapshot so a
    /// per-panel theme change re-renders MainPanel — `renderer.theme()` is
    /// interior-mutable and not otherwise observed by `eq`. Each frame inlines
    /// its theme's `--psp-*` block only when it diverges from the host theme.
    pub panel_themes: Vec<(String, Option<String>)>,

    /// The master (filter-source) panel ids, sorted. A snapshot so a master
    /// toggle re-renders MainPanel — the role set is interior-mutable on
    /// `Workspace` and not otherwise observed by `eq`. Drives each tab's
    /// broadcast badge.
    pub panel_masters: Vec<PanelId>,

    /// Element-level global filters (fed by master/detail selection), threaded
    /// to the `StatusBar` where the global-filter chips are rendered.
    pub global_filters: Vec<perspective_client::config::Filter>,

    /// Remove the global filter at this index (a chip's × in the `StatusBar`).
    pub on_remove_global_filter: Callback<usize>,

    /// The multi-panel model, for per-panel `Renderer`/`Session` access when
    /// reconciling `insertPanel`/`removePanel`.
    pub workspace: Workspace,

    /// State (the *active* panel's handles — for the shared status bar).
    pub session: Session,
    pub renderer: Renderer,
    pub presentation: Presentation,
}

impl PartialEq for MainPanelProps {
    fn eq(&self, rhs: &Self) -> bool {
        self.session_props == rhs.session_props
            && self.renderer_props == rhs.renderer_props
            && self.presentation_props == rhs.presentation_props
            && self.is_settings_open == rhs.is_settings_open
            && self.is_empty == rhs.is_empty
            && self.has_clients == rhs.has_clients
            && self.status == rhs.status
            && self.show_status == rhs.show_status
            && self.is_workspace_open == rhs.is_workspace_open
            && self.panel_ids == rhs.panel_ids
            && self.panel_titles == rhs.panel_titles
            && self.panel_themes == rhs.panel_themes
            && self.panel_masters == rhs.panel_masters
            && self.global_filters == rhs.global_filters
            && self.workspace == rhs.workspace
            && self.session == rhs.session
            && self.renderer == rhs.renderer
            && self.presentation == rhs.presentation
    }
}

impl MainPanelProps {
    fn is_title(&self) -> bool {
        self.session_props.title.is_some()
    }

    pub(super) fn effective_panel_theme(&self, id: &str) -> Option<String> {
        self.panel_themes
            .iter()
            .find(|(pid, _)| pid == id)
            .and_then(|(_, theme)| theme.clone())
            .or_else(|| self.presentation_props.workspace_theme.clone())
    }
}

pub struct MainPanel {
    main_panel_ref: NodeRef,

    /// The `<regular-layout>` element hosting the panel cells.
    layout: web_sys::HtmlElement,

    /// Panel slots currently placed in `layout`'s grid, reconciled against
    /// `panel_ids` on each render so we `insertPanel`/`removePanel` exactly
    /// once per add/remove.
    inserted: Vec<String>,

    /// `regular-layout-update` listener (close detection); kept alive here and
    /// attached to the layout element once in `rendered`.
    _layout_update_listener: Closure<dyn FnMut(web_sys::Event)>,

    /// `regular-layout-preview` listener, for the panels a drag reveals.
    _layout_preview_listener: Closure<dyn FnMut(web_sys::Event)>,

    /// `regular-layout-select` listener (active-panel sync); kept alive here
    /// and attached alongside the update listener.
    _layout_select_listener: Closure<dyn FnMut(web_sys::Event)>,

    /// `regular-layout-before-resize` listener (presize hook); kept alive here
    /// and attached alongside the others.
    _layout_before_resize_listener: Closure<dyn FnMut(web_sys::Event)>,

    /// `contextmenu` listener on the viewer HOST element — one stable attach
    /// point covering every surface (panels, status bar, sidebars),
    /// independent of the layout reconcile; attached once in `rendered` and
    /// REMOVED in `destroy`, since the host outlives this component's Yew
    /// app. Imperative — not a Yew `oncontextmenu` — because the plugin body
    /// is light-DOM attached by the renderer (its DOM parent is the host,
    /// not the frame), so Yew's delegated handler never matches a
    /// right-click there; a native listener sees every surface — shadow
    /// chrome and slotted light DOM alike — on the composed path.
    _contextmenu_listener: Closure<dyn FnMut(web_sys::Event)>,

    /// Opens the context menu from a touch held on the viewer host.
    _long_press: crate::ui::LongPress,

    /// Bubble-phase primary-button `pointerdown` listener on the viewer host
    /// that activates the panel whose frame is on the event's composed path.
    _pointerdown_listener: Closure<dyn FnMut(web_sys::Event)>,

    /// The `<regular-layout>` ELEMENT the layout listeners are attached to.
    /// Compared by identity in `reconcile` — if the element is ever a
    /// different instance (it should never be: the render keys it into a
    /// fully-keyed sibling list precisely so Yew reuses it), the listeners
    /// are re-attached and `inserted` is reset so the fresh (empty) layout
    /// is repopulated instead of silently orphaning every panel. A latched
    /// `bool` here once turned an unkeyed-diff element replacement into
    /// "Duplicate commits into an EMPTY tree with no `before-resize`
    /// listener": the old element left the DOM with the committed tree and
    /// every listener, and nothing ever noticed.
    listener_target: Option<web_sys::HtmlElement>,

    /// Ids gone from the model whose `removePanel` has been issued to the
    /// layout and not yet committed.
    pending_removals: HashSet<String>,

    /// The in-flight panel drag, from its first `BeforeResize` until it is
    /// dropped on `LayoutUpdated` (the drop).
    drag: Option<presize::DragSession>,

    /// Panels currently *hidden* behind an unselected index of a tab stack,
    /// recomputed from the layout tree on every `regular-layout-update` and
    /// `regular-layout-preview`.
    /// Drives each tab's `visible` prop (`PanelTab` marks the front tab of
    /// every stack, not just the active panel). Empty until the first layout
    /// update — every panel starts visible.
    hidden_tabs: HashSet<String>,

    /// The visible panel of the layout's top-left stack, recomputed with
    /// `hidden_tabs`.
    top_left_tab: Option<String>,

    /// The open context menu, `None` when closed. A request with no panel
    /// and no chrome is the target-less stage menu ("New" only). Rendered as
    /// a cursor-anchored [`PanelMenu`](self::panel_menu::PanelMenu) overlay.
    context_menu: Option<Rc<MenuRequest>>,

    /// The custom commands of the open context menu.
    context_menu_commands: PtrEqRc<ResolvedCommands>,

    /// The context-menu gesture whose custom commands are still resolving.
    pending_menu: Option<Rc<MenuRequest>>,

    /// Id of the currently maximized panel (via `regular-layout.maximize`), or
    /// `None`. Transient (regular-layout doesn't persist it); drives the
    /// Maximize/Restore menu label. Cleared when the panel leaves the layout.
    maximized: Option<String>,

    /// `Workspace::staged_changed` → [`MainPanelMsg::StagedChanged`] on THIS
    /// component's scope (see the message doc for why not the root's).
    _staged_sub: crate::utils::Subscription,

    /// `Workspace::layout_staged` → [`MainPanelMsg::LayoutStaged`].
    _layout_staged_sub: crate::utils::Subscription,
}

impl Component for MainPanel {
    type Message = MainPanelMsg;
    type Properties = MainPanelProps;

    fn create(ctx: &Context<Self>) -> Self {
        let cb = ctx.link().callback(|_: ()| MainPanelMsg::LayoutUpdated);
        let workspace = ctx.props().workspace.clone();
        let listener = Closure::wrap(Box::new(move |event: web_sys::Event| {
            if RegularLayout::is_user_update(&event) {
                workspace.mark_layout();
            }

            cb.emit(())
        }) as Box<dyn FnMut(web_sys::Event)>);

        let preview_cb = ctx.link().callback(MainPanelMsg::LayoutPreviewed);
        let preview_listener = Closure::wrap(Box::new(move |event: web_sys::Event| {
            if let Some(custom) = event.dyn_ref::<web_sys::CustomEvent>()
                && let Ok(tree) = custom.detail().into_serde_ext()
            {
                preview_cb.emit(tree);
            }
        }) as Box<dyn FnMut(web_sys::Event)>);

        let select_cb = ctx.link().callback(MainPanelMsg::TabSelected);
        let select_listener = Closure::wrap(Box::new(move |event: web_sys::Event| {
            #[derive(serde::Deserialize)]
            struct SelectDetail {
                name: String,
            }

            if let Some(custom) = event.dyn_ref::<web_sys::CustomEvent>()
                && let Ok(SelectDetail { name }) = custom.detail().into_serde_ext()
            {
                select_cb.emit(name);
            }
        }) as Box<dyn FnMut(web_sys::Event)>);

        // `preventDefault()` synchronously suspends the layout's resize commit
        // (the event is cancelable); the component then pre-sizes each panel
        // and calls `resumeResize` to release it (see
        // `MainPanelMsg::BeforeResize`).
        let before_resize_cb = ctx.link().callback(MainPanelMsg::BeforeResize);
        let before_resize_listener = Closure::wrap(Box::new(move |event: web_sys::Event| {
            event.prevent_default();
            before_resize_cb.emit(event);
        }) as Box<dyn FnMut(web_sys::Event)>);

        // Imperative `contextmenu` listener: a right-click on a panel opens
        // its menu, targeting the frame on the event's composed path, a
        // right-click on a stage with no panels opens the target-less stage
        // menu, and a right-click anywhere else opens the chrome menu of
        // the innermost surface on the path, noting the active column row.
        // The NATIVE menu is kept for editable
        // targets (inputs, textareas, contenteditable — cut/copy/paste) and
        // anything inside an open `PortalModal` (every modal host is a
        // light-DOM viewer child in the modal slot — this menu included, so
        // without the carve-out a right-click in any open dropdown would
        // re-open the menu underneath it).
        let contextmenu_cb = ctx
            .link()
            .callback(|(id, x, y, origin)| MainPanelMsg::ContextMenu(id, x, y, origin));
        let viewer_elem = ctx.props().presentation.viewer_elem().clone();
        let contextmenu_listener = Closure::wrap(Box::new(move |event: web_sys::Event| {
            // Shift+right-click passes through to the native browser menu.
            if event.unchecked_ref::<web_sys::MouseEvent>().shift_key() {
                return;
            }

            let path = event.composed_path();
            let is_editable = path.get(0).dyn_ref::<web_sys::HtmlElement>().is_some_and(
                |el: &web_sys::HtmlElement| {
                    el.tag_name().eq_ignore_ascii_case("input")
                        || el.tag_name().eq_ignore_ascii_case("textarea")
                        || el.is_content_editable()
                },
            );

            if is_editable {
                return;
            }

            let mut panel_id = None;
            let mut is_empty_stage = false;
            let mut chrome = None;
            let mut column_row = None;
            let mut is_active_column = false;
            for i in 0..path.length() {
                let node = path.get(i);
                let Some(el) = node.dyn_ref::<web_sys::Element>() else {
                    continue;
                };

                if el == viewer_elem.unchecked_ref::<web_sys::Element>() {
                    break;
                }

                if el.slot() == crate::ui::MODAL_SLOT {
                    return;
                }

                if el.tag_name().eq_ignore_ascii_case("regular-layout-frame")
                    && let Some(name) = el.get_attribute("name")
                {
                    panel_id = Some(name);
                    break;
                }

                if column_row.is_none() && el.class_list().contains("column-selector-column") {
                    column_row = el
                        .get_attribute("data-index")
                        .and_then(|index| index.parse::<usize>().ok());
                }

                let surface = match el.id().as_str() {
                    "active-columns" => {
                        is_active_column = true;
                        None
                    },
                    "main_panel_container" => {
                        is_empty_stage = el
                            .query_selector("regular-layout-frame")
                            .ok()
                            .flatten()
                            .is_none();

                        Some(ChromeSurface::Layout)
                    },
                    "settings_panel" | "app_panel" => Some(ChromeSurface::PanelSettings),
                    "workspace_drawer" => Some(ChromeSurface::WorkspaceSettings),
                    "modal_panel" => Some(ChromeSurface::ColumnSettings),
                    "status_bar" => Some(ChromeSurface::StatusBar),
                    "main_column_container" => Some(ChromeSurface::Layout),
                    _ => None,
                };

                chrome = chrome.or(surface);
            }

            let origin = if panel_id.is_some() {
                MenuOrigin::Body
            } else if is_empty_stage {
                MenuOrigin::Stage
            } else {
                MenuOrigin::Chrome(
                    chrome.unwrap_or(ChromeSurface::Layout),
                    column_row.filter(|_| is_active_column),
                )
            };

            event.prevent_default();
            let mouse = event.unchecked_ref::<web_sys::MouseEvent>();

            contextmenu_cb.emit((
                panel_id,
                mouse.client_x() as f64,
                mouse.client_y() as f64,
                origin,
            ));
        }) as Box<dyn FnMut(web_sys::Event)>);

        let pointerdown_cb = ctx.link().callback(MainPanelMsg::PanelPointerDown);
        let viewer_elem = ctx.props().presentation.viewer_elem().clone();
        let pointerdown_listener = Closure::wrap(Box::new(move |event: web_sys::Event| {
            if event.unchecked_ref::<web_sys::MouseEvent>().button() == 0
                && let Some(frame) = panel_frame_on_path(&event, viewer_elem.unchecked_ref())
                && !frame.class_list().contains("closing")
                && let Some(name) = frame.get_attribute("name")
            {
                pointerdown_cb.emit(name);
            }
        }) as Box<dyn FnMut(web_sys::Event)>);

        let staged_sub = {
            use crate::utils::AddListener;
            let cb = ctx.link().callback(|_: ()| MainPanelMsg::StagedChanged);
            ctx.props()
                .workspace
                .staged_changed()
                .add_listener(move |()| cb.emit(()))
        };

        let layout_staged_sub = {
            use crate::utils::AddListener;
            let cb = ctx.link().callback(|_: ()| MainPanelMsg::LayoutStaged);
            ctx.props()
                .workspace
                .layout_staged()
                .add_listener(move |()| cb.emit(()))
        };

        Self {
            main_panel_ref: NodeRef::default(),
            layout: create_scoped_element(RegularLayout::TAG_NAME, &internal_registry())
                .unchecked_into(),
            inserted: Vec::new(),
            pending_removals: HashSet::new(),
            _layout_update_listener: listener,
            _layout_preview_listener: preview_listener,
            _layout_select_listener: select_listener,
            _layout_before_resize_listener: before_resize_listener,
            _contextmenu_listener: contextmenu_listener,
            _long_press: crate::ui::LongPress::new(ctx.props().presentation.viewer_elem()),
            _pointerdown_listener: pointerdown_listener,
            listener_target: None,
            drag: None,
            hidden_tabs: HashSet::new(),
            top_left_tab: None,
            context_menu: None,
            context_menu_commands: PtrEqRc::default(),
            pending_menu: None,
            maximized: None,
            _staged_sub: staged_sub,
            _layout_staged_sub: layout_staged_sub,
        }
    }

    fn update(&mut self, ctx: &Context<Self>, msg: Self::Message) -> bool {
        match msg {
            MainPanelMsg::PointerEvent(event) => self.on_pointer_event(ctx, event),
            MainPanelMsg::StagedChanged => true,
            MainPanelMsg::LayoutStaged => true,
            MainPanelMsg::LayoutUpdated => self.on_layout_updated(ctx),
            MainPanelMsg::LayoutPreviewed(tree) => self.on_layout_previewed(ctx, tree),
            MainPanelMsg::TabSelected(name) => self.on_tab_selected(ctx, name),
            MainPanelMsg::PanelPointerDown(name) => self.on_panel_pointer_down(ctx, name),
            MainPanelMsg::ContextMenu(id, x, y, origin) => {
                self.on_context_menu(ctx, id, x, y, origin)
            },
            MainPanelMsg::ContextMenuResolved(request, commands) => {
                self.on_context_menu_resolved(ctx, request, commands)
            },
            MainPanelMsg::CustomCommand(key) => self.on_custom_command(ctx, key),
            MainPanelMsg::CloseContextMenu => self.on_close_context_menu(),
            MainPanelMsg::Command(cmd) => self.on_command(ctx, cmd),
            MainPanelMsg::BeforeResize(event) => self.on_before_resize(ctx, event),
        }
    }

    fn changed(&mut self, ctx: &Context<Self>, old: &Self::Properties) -> bool {
        self.close_unstaged_panels(ctx, old);
        ctx.props() != old
    }

    fn rendered(&mut self, ctx: &Context<Self>, first_render: bool) {
        // The `contextmenu` listener attaches to the viewer HOST element —
        // one stable attach point covering every surface (panels, status
        // bar, sidebars), decoupled from the layout reconcile. Panel
        // right-clicks reach it through their frames on the composed path;
        // everything else resolves to the active panel (or the stage menu).
        if first_render {
            let viewer_elem = ctx.props().presentation.viewer_elem();
            let _ = viewer_elem.add_event_listener_with_callback(
                "contextmenu",
                self._contextmenu_listener.as_ref().unchecked_ref(),
            );

            let _ = viewer_elem.add_event_listener_with_callback(
                "pointerdown",
                self._pointerdown_listener.as_ref().unchecked_ref(),
            );
        }

        self.size_staging_wrappers(ctx);
        self.reconcile(ctx);
    }

    fn view(&self, ctx: &Context<Self>) -> Html {
        self.render(ctx)
    }

    fn destroy(&mut self, ctx: &Context<Self>) {
        // The host element outlives this component (`delete()` tears down
        // the Yew app, not the custom element), so the listeners must not
        // dangle into dropped `Closure`s.
        let viewer_elem = ctx.props().presentation.viewer_elem();
        let _ = viewer_elem.remove_event_listener_with_callback(
            "contextmenu",
            self._contextmenu_listener.as_ref().unchecked_ref(),
        );

        let _ = viewer_elem.remove_event_listener_with_callback(
            "pointerdown",
            self._pointerdown_listener.as_ref().unchecked_ref(),
        );
    }
}

/// The innermost `regular-layout-frame` on `event`'s composed path below
/// `viewer_elem`.
fn panel_frame_on_path(
    event: &web_sys::Event,
    viewer_elem: &web_sys::Element,
) -> Option<web_sys::Element> {
    event
        .composed_path()
        .iter()
        .filter_map(|node| node.dyn_into::<web_sys::Element>().ok())
        .take_while(|el| el != viewer_elem)
        .find(|el| el.tag_name().eq_ignore_ascii_case("regular-layout-frame"))
}

impl MainPanel {
    /// Report closed every panel gone from the model that the layout never
    /// held, since it has no commit to wait for.
    fn close_unstaged_panels(&self, ctx: &Context<Self>, old: &MainPanelProps) {
        for id in &old.panel_ids {
            if !ctx.props().panel_ids.contains(id)
                && !self.inserted.iter().any(|n| n == id.as_str())
            {
                ctx.props().on_panel_closed.emit(id.as_str().to_owned());
            }
        }
    }
}
