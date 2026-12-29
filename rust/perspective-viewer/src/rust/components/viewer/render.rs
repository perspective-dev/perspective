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

//! The root component's view model and view: composition of the settings
//! pane, the two drawers, and the multi-panel `MainPanel`.
//!
//! INVARIANT: `#main_column_container` is ALWAYS drawn, and the settings pane
//! and both drawers are `if` blocks of their own beside the main panel —
//! toggling one only adds/removes that block, never remounts the main panel
//! (a remount would tear down `<regular-layout>` + the plugin `<slot>`s).

use std::rc::Rc;

use perspective_ui::{Dyn, Memo, View, html};

use super::msg::{Divider, PaneTarget};
use super::{Context, Link, PerspectiveViewer};
use crate::components::column_settings_sidebar::drawer::{
    ColumnSettingsDrawer, ColumnSettingsDrawerProps,
};
use crate::components::main_panel::{MainPanelIsland, MainPanelProps};
use crate::components::panel_command::PanelCommand;
use crate::components::settings_panel::{SettingsPanel, SettingsPanelProps};
use crate::components::view_label::ViewLabel;
use crate::components::workspace_panel::drawer::{WorkspaceDrawer, WorkspaceDrawerProps};
use crate::config::SettingsUpdate;
use crate::presentation::ColumnSettingsTarget;
use crate::queries::*;
use crate::renderer::{LocalKeyRcRefCellVecPluginRecordExt, PLUGIN_REGISTRY};
use crate::session::TableLoadState;
use crate::ui::FontLoaderStatus;
use crate::ui::containers::split_panel::SplitPanes;
use crate::ui::reducer::field;
use crate::utils::PtrEqRc;

impl PerspectiveViewer {
    /// The registered plugin names, for the empty-stage plugin selector.
    /// Cached by VALUE so an unchanged registry keeps the same `PtrEqRc`
    /// (which compares by pointer) and does not re-render `SettingsPanel`.
    fn registry_plugin_names(&self) -> PtrEqRc<Vec<String>> {
        let names = PLUGIN_REGISTRY
            .plugin_configs()
            .iter()
            .map(|c| c.name.clone())
            .collect::<Vec<_>>();

        let mut cached = self.registry_plugins.borrow_mut();
        if **cached != names {
            *cached = PtrEqRc::new(names);
        }

        cached.clone()
    }

    pub(super) fn shown(&self, ctx: &Context) -> Shown {
        let presentation = &ctx.props().presentation;
        let renderer = &self.active_renderer();
        let session = &self.active_session();
        let session_props = session.store().get();
        let renderer_props = renderer.store().get();
        let presentation_props = presentation.store().get();
        let workspace_props = ctx.props().workspace.store().get();
        presentation.dragdrop().get();

        // EMPTY STAGE: zero panels and no pending `load()`. The chrome binds
        // the detached `empty_*` engines, which have no table — so the
        // table-loaded gates below also admit this mode explicitly.
        let is_empty = workspace_props.is_empty_stage;
        let is_settings_open = self.settings_open
            && (is_empty || matches!(session_props.has_table, Some(TableLoadState::Loaded)));

        let on_open_expr_panel =
            ctx.link()
                .callback(|link, c: crate::presentation::OpenColumnSettings| {
                    link.open_column_settings(c.target, c.tab, None, c.tab.is_none())
                });

        let on_close_settings = ctx
            .link()
            .callback(|link, ()| link.toggle_settings(None, true, None));
        let on_debug = ctx.link().callback(|link, _| link.toggle_debug());
        let selected_column = get_current_column_locator(
            &presentation_props.open_column_settings,
            renderer,
            &session_props.config,
            &session_props.metadata,
        );

        let selected_tab = presentation_props.open_column_settings.tab;
        // The empty renderer never selects a plugin (selecting before the
        // real plugins register pins its store to `Debug`), so its props
        // carry no plugin list — read the registry instead.
        let available_plugins = if is_empty {
            self.registry_plugin_names()
        } else {
            renderer_props.available_plugins.clone()
        };
        let on_select_tab = ctx
            .link()
            .callback(|link, x| link.settings_panel_tab_changed(x));
        let on_auto_width = ctx
            .link()
            .callback(|link, x| link.settings_panel_auto_width(x));
        let active_id = workspace_props.active.clone();
        let panel_error = active_id.as_ref().and_then(|id| {
            workspace_props
                .status
                .errored
                .iter()
                .find(|(x, _)| x == id)
                .map(|(_, error)| error.clone())
        });

        let can_reconnect = active_id.as_ref().is_some_and(|id| {
            workspace_props
                .status
                .clients
                .iter()
                .any(|client| client.can_reconnect && client.panels.contains(id))
        });

        let settings_panel = is_settings_open.then(|| SettingsPanelProps {
            on_close: on_close_settings,
            is_empty,
            error: panel_error,
            can_reconnect,
            on_resize: self.on_resize.clone(),
            on_select_column: on_open_expr_panel,
            is_debug: self.debug_open,
            on_debug,
            available_plugins,
            selected_tab: self.settings_geometry.selected_tab,
            auto_width: self.settings_geometry.auto_width,
            on_dimensions_reset: self.on_settings_panel_dimensions_reset.clone(),
            on_select_tab,
            on_auto_width,
            presentation: presentation.clone(),
            renderer: renderer.clone(),
            session: session.clone(),
            workspace: ctx.props().workspace.clone(),
        });

        let on_settings = ctx
            .link()
            .callback(|link, ()| link.toggle_settings(None, true, None));

        let on_select_tab = ctx
            .link()
            .callback(|link, x| link.column_settings_tab_changed(x));
        let is_pinned = self.settings_geometry.column_settings_pinned;
        let selected_column = selected_column.filter(|_| !is_empty);
        let column_settings_panel =
            selected_column.map(|selected_column| ColumnSettingsDrawerProps {
                selected_column,
                selected_tab,
                on_close: self.on_close_column_settings.clone(),
                width_override: self.settings_geometry.column_settings_width_override,
                auto_width: self.settings_geometry.column_settings_auto_width,
                on_auto_width: ctx
                    .link()
                    .callback(|link, x| link.column_settings_panel_auto_width(x)),
                is_pinned,
                on_toggle_pin: ctx
                    .link()
                    .callback(|link, ()| link.toggle_column_settings_pin()),
                on_select_tab,
                on_reset: ctx.link().callback(|link, ()| {
                    link.divider_move(Divider::ColumnSettings, PaneTarget::Natural)
                }),
                on_resize: ctx.link().callback(|link, (x, _): (i32, i32)| {
                    link.divider_move(Divider::ColumnSettings, PaneTarget::Width(x))
                }),
                on_resize_finished: ctx
                    .link()
                    .callback(|link, ()| link.divider_finish(Divider::ColumnSettings)),
                presentation: presentation.clone(),
                renderer: renderer.clone(),
                session: session.clone(),
                workspace: ctx.props().workspace.clone(),
            });

        let drawer = self.workspace_drawer.shown;
        let workspace_drawer = drawer.open.then(|| {
            let workspace = &ctx.props().workspace;
            let panels = workspace
                .panels()
                .into_iter()
                .filter(|panel| panel.session.get_table().is_some())
                .map(|panel| ViewLabel {
                    id: panel.id.as_str().to_owned(),
                    title: panel.session.get_title().filter(|t| !t.is_empty()),
                    derivable: crate::tasks::can_derive_view(&panel.session, &panel.renderer),
                })
                .collect::<Vec<_>>();

            let on_activate_panel = {
                let host = self.host.clone();
                ctx.link().batch_callback(move |link, id: String| {
                    if let Some(layout) = host.layout_element() {
                        let _ = layout.select_by_user(&id);
                    }

                    link.set_active_panel(id, None);
                    link.toggle_settings(Some(SettingsUpdate::Update(true)), true, None);
                })
            };

            WorkspaceDrawerProps {
                host: self.host.clone(),
                status: workspace_props.status.clone(),
                selected_tab: self.workspace_drawer.selected_tab,
                is_pinned: drawer.pinned,
                panels: std::rc::Rc::new(panels),
                active_panel: is_settings_open
                    .then(|| workspace_props.active.clone())
                    .flatten()
                    .map(|id| id.to_string()),
                size: self.workspace_drawer.width_override,
                on_close: ctx
                    .link()
                    .callback(|link, ()| link.toggle_workspace_drawer(Some(false), None)),
                on_toggle_pin: ctx
                    .link()
                    .callback(|link, ()| link.toggle_workspace_drawer_pin()),
                on_select_tab: ctx.link().callback(|link, x| link.workspace_tab_changed(x)),
                on_close_panel: ctx.link().callback(|link, id| link.close_panel(id, None)),
                on_activate_panel,
                on_reset: ctx.link().callback(|link, ()| {
                    link.divider_move(Divider::Workspace, PaneTarget::Natural)
                }),
                on_resize: ctx.link().callback(|link, (x, _): (i32, i32)| {
                    link.divider_move(Divider::Workspace, PaneTarget::Width(x))
                }),
                on_resize_finished: ctx
                    .link()
                    .callback(|link, ()| link.divider_finish(Divider::Workspace)),
            }
        });

        let on_reset = ctx
            .link()
            .callback(|link, all| link.reset_panel(None, all, None));
        let main_panel = MainPanelProps {
            on_settings,
            on_reset,
            on_activate_panel: ctx
                .link()
                .callback(|link, id| link.set_active_panel(id, None)),
            on_close_panel: ctx.link().callback(|link, id| link.close_panel(id, None)),
            on_panel_closed: ctx.link().callback(|link, x| link.panel_closed(x)),
            on_panel_command: ctx.link().batch_callback(
                |link, (id, cmd): (String, PanelCommand)| match cmd {
                    PanelCommand::New => link.new_panel(id),
                    PanelCommand::NewFrom { client, table } => link.new_panel_from(client, table),
                    PanelCommand::Duplicate => link.duplicate_panel(id),
                    PanelCommand::Derive => link.derive_panel(id),
                    PanelCommand::NewFromPanel(source) => link.duplicate_panel(source),
                    PanelCommand::Reset => link.reset_panel(Some(id), false, None),
                    PanelCommand::ToggleMaster => link.toggle_master(id),
                    PanelCommand::Close => link.close_panel(id, None),
                    PanelCommand::ColumnSettings(column) => {
                        link.set_active_panel(id, None);
                        link.open_settings_with_column(ColumnSettingsTarget::Column(column));
                    },
                    PanelCommand::PanelSettings => {
                        link.set_active_panel(id, None);
                        link.toggle_settings(Some(SettingsUpdate::Update(true)), true, None);
                    },
                    PanelCommand::ClosePanelSettings => {
                        link.toggle_settings(Some(SettingsUpdate::Update(false)), true, None)
                    },
                    PanelCommand::CloseWorkspaceSettings => {
                        link.toggle_workspace_drawer(Some(false), None)
                    },
                    PanelCommand::CloseColumnSettings => {
                        link.open_column_settings(None, None, None, false)
                    },
                    PanelCommand::Maximize
                    | PanelCommand::Restore
                    | PanelCommand::DuplicateColumn(..)
                    | PanelCommand::FillColumns(..) => {},
                },
            ),
            is_settings_open,
            is_empty,
            has_clients: workspace_props.has_clients,
            status: workspace_props.status.clone(),
            show_status: !drawer.open,
            is_workspace_open: drawer.open,
            on_status_click: ctx
                .link()
                .callback(|link, ()| link.status_indicator_clicked()),
            panel_ids: workspace_props.panel_ids.clone(),
            panel_titles: workspace_props
                .panel_ids
                .iter()
                .map(|id| {
                    let title = workspace_props
                        .titles
                        .iter()
                        .find(|(x, _)| x == id)
                        .and_then(|(_, title)| title.clone());
                    (id.as_str().to_owned(), title)
                })
                .collect::<Vec<_>>(),
            panel_themes: workspace_props
                .panel_ids
                .iter()
                .map(|id| {
                    (
                        id.as_str().to_owned(),
                        ctx.props()
                            .workspace
                            .panel(id)
                            .and_then(|p| p.renderer.theme()),
                    )
                })
                .collect::<Vec<_>>(),
            panel_masters: workspace_props.masters.clone(),
            workspace: ctx.props().workspace.clone(),
            layout: ctx.props().layout.clone(),
            global_filters: workspace_props.global_filters.clone(),
            on_remove_global_filter: ctx.link().callback(|link, x| link.remove_global_filter(x)),
            presentation: presentation.clone(),
            renderer: renderer.clone(),
            session: session.clone(),
        };

        let fonts = (!matches!(self.fonts.get_status(), FontLoaderStatus::Finished))
            .then(|| self.fonts.get_fonts().clone());

        Shown {
            is_single_panel: workspace_props.placed_count == 1,
            pane_width: self.settings_geometry.pane_width_override,
            settings_panel,
            column_settings_panel,
            workspace_drawer,
            main_panel: Some(main_panel),
            fonts,
        }
    }
}

/// What the root shows, as of the last time it was drawn.
#[derive(Clone, Default, PartialEq, perspective_ui::Store)]
pub(super) struct Shown {
    is_single_panel: bool,

    /// The width the settings pane is held at, when the divider was moved.
    pane_width: Option<i32>,
    settings_panel: Option<SettingsPanelProps>,
    column_settings_panel: Option<ColumnSettingsDrawerProps>,
    workspace_drawer: Option<WorkspaceDrawerProps>,
    main_panel: Option<MainPanelProps>,

    /// The fonts being preloaded, or `None` once they are loaded.
    fonts: Option<Vec<(String, String)>>,
}

/// What `find` gives, which keeps its last value once `find` gives none.
fn held<T: Clone + 'static>(find: impl Fn() -> Option<T> + 'static) -> Dyn<T> {
    let last = std::cell::RefCell::new(None);
    Dyn::new(move || {
        if let Some(next) = find() {
            *last.borrow_mut() = Some(next);
        }

        last.borrow().clone().unwrap()
    })
}

/// What the root shows, each part of which changes only when its value
/// does.
#[derive(Clone)]
pub(super) struct Model {
    is_single_panel: Dyn<bool>,
    pane_width: Dyn<Option<i32>>,
    settings_panel: Dyn<Option<SettingsPanelProps>>,
    column_settings_panel: Dyn<Option<ColumnSettingsDrawerProps>>,
    workspace_drawer: Dyn<Option<WorkspaceDrawerProps>>,
    main_panel: Dyn<Option<MainPanelProps>>,
    fonts: Dyn<Option<Vec<(String, String)>>>,
}

impl Model {
    pub(super) fn new(shown: &Memo<Shown>) -> Self {
        let shown = Dyn::new({
            let shown = shown.clone();
            move || shown.get()
        });

        Self {
            is_single_panel: field(&shown, |x| x.is_single_panel),
            pane_width: field(&shown, |x| x.pane_width),
            settings_panel: field(&shown, |x| x.settings_panel),
            column_settings_panel: field(&shown, |x| x.column_settings_panel),
            workspace_drawer: field(&shown, |x| x.workspace_drawer),
            main_panel: field(&shown, |x| x.main_panel),
            fonts: field(&shown, |x| x.fonts),
        }
    }

    fn is_single_panel(&self) -> bool {
        self.is_single_panel.get()
    }

    fn pane_width(&self) -> Option<i32> {
        self.pane_width.get()
    }

    fn settings_panel(&self) -> Option<SettingsPanelProps> {
        self.settings_panel.get()
    }

    fn column_settings_panel(&self) -> Option<ColumnSettingsDrawerProps> {
        self.column_settings_panel.get()
    }

    fn workspace_drawer(&self) -> Option<WorkspaceDrawerProps> {
        self.workspace_drawer.get()
    }

    fn main_panel(&self) -> Option<MainPanelProps> {
        self.main_panel.get()
    }

    fn fonts(&self) -> Option<Vec<(String, String)>> {
        self.fonts.get()
    }
}

/// The view of the root, over what it shows.
pub(super) fn root_view(shown: Model, link: Link) -> View {
    let class = {
        let shown = shown.clone();
        move || shown.is_single_panel().then_some("only-child")
    };

    let on_reset: Rc<dyn Fn()> = Rc::new({
        let link = link.clone();
        move || link.divider_move(Divider::Settings, PaneTarget::Natural)
    });

    let on_resize: Rc<dyn Fn(i32, i32)> = Rc::new({
        let link = link.clone();
        move |x, _| link.divider_move(Divider::Settings, PaneTarget::Width(x))
    });

    let on_resize_finished: Rc<dyn Fn()> = Rc::new(move || link.divider_finish(Divider::Settings));

    let settings: Rc<dyn Fn() -> View> = Rc::new({
        let shown = shown.clone();
        move || {
            let props = held({
                let shown = shown.clone();
                move || shown.settings_panel()
            });

            html! { <SettingsPanel props={props} /> }
        }
    });

    let pane_width = {
        let shown = shown.clone();
        move || shown.pane_width()
    };

    html! {
        <div id="component_container" class={class()}>
            <slot name="modal" />
            <div id="layout_area">
                <div id="app_panel" class="split-panel orient-reverse">
                    if shown.settings_panel().is_some() {
                        <SplitPanes
                            reverse={true}
                            deferred={|| true}
                            size={pane_width.clone()}
                            on_reset={on_reset.clone()}
                            on_resize={on_resize.clone()}
                            on_resize_finished={on_resize_finished.clone()}
                            first={settings.clone()}
                        />
                    }
                    <div id="main_column_container">
                        if shown.workspace_drawer().is_some() {
                            <WorkspaceDrawer props={held({
                                let drawer = shown.clone();
                                move || drawer.workspace_drawer()
                            })} />
                        }
                        if shown.main_panel().is_some() {
                            <MainPanelIsland props={held({
                                let main = shown.clone();
                                move || main.main_panel()
                            })} />
                        }
                        if shown.column_settings_panel().is_some() {
                            <ColumnSettingsDrawer props={held({
                                let column = shown.clone();
                                move || column.column_settings_panel()
                            })} />
                        }
                    </div>
                </div>
            </div>
        </div>
        if shown.fonts().is_some() {
            <style>":host{opacity:0!important;}"</style>
            for (family, weight) in shown.fonts().unwrap_or_default() {
                <span style={format!("opacity:0;font-family:\"{family}\";font-weight:{weight}")}>
                    "ABCDΔ"
                </span>
            }
        }
    }
}
