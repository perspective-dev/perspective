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

mod column_selector;
mod debug_panel;
mod empty_placeholder;
mod plugin_selector;
mod plugin_tab;

use std::rc::Rc;

use perspective_client::config::ViewConfigUpdate;
use perspective_js::utils::ApiFuture;
use perspective_ui::{Dyn, Scope, View, after_commit, component, html, untracked};
use web_sys::PointerEvent;

use self::column_selector::ColumnSelector;
use self::debug_panel::DebugPanel;
use self::empty_placeholder::EmptyPlaceholder;
use self::plugin_selector::PluginSelector;
use self::plugin_tab::PluginTab;
use crate::config::PluginUpdate;
use crate::presentation::{
    ColumnLocator, ColumnSettingsTarget, OpenColumnSettings, Presentation, PresentationPropsStore,
};
use crate::queries::{StatusError, classify_column, is_pivot_column};
use crate::renderer::*;
use crate::session::column_defaults_update::*;
use crate::session::*;
use crate::tasks::{reconnect_client, update_plugin_and_render};
use crate::ui::reducer::field;
use crate::ui::widgets::{ErrorDialog, SidebarCloseButton};
use crate::utils::*;
use crate::workspace::Workspace;

#[derive(Clone)]
pub struct SettingsPanelProps {
    pub on_close: Callback<()>,

    /// The element is an EMPTY STAGE (zero panels): `session`/`renderer`
    /// are the detached empty engines. The plugin selector is browse-only
    /// (a pick touches no engine state and does not affect the first
    /// panel), and the table-bound tabs render [`EmptyPlaceholder`].
    pub is_empty: bool,

    /// The active panel's error, shown as a dialog above its Query and Style
    /// tabs, which are inert while it is set.
    pub error: Option<StatusError>,

    /// Whether the dialog offers Reconnect for the active panel's `Client`.
    pub can_reconnect: bool,
    pub on_resize: Rc<PubSub<()>>,
    pub on_select_column: Callback<OpenColumnSettings>,
    pub on_debug: Callback<()>,
    pub is_debug: bool,

    pub available_plugins: PtrEqRc<Vec<String>>,

    /// Controlled: the currently selected tab. Lifted to `PerspectiveViewer`
    /// so that messages like `OpenColumnSettings` can revert the tab without
    /// the panel owning the state.
    pub selected_tab: SelectedTab,

    /// Controlled: the running max of measured tab widths. Lifted so that
    /// `SettingsPanelSizeUpdate(None)` (divider reset) can clear it.
    pub auto_width: f64,

    /// Callback invoked when the user clicks a tab.
    pub on_select_tab: Callback<SelectedTab>,

    /// Callback invoked by tab subtrees reporting their natural width.
    pub on_auto_width: Callback<f64>,

    /// Fires when the outer split-panel divider is reset; threaded into
    /// `ColumnSelector` so its inner `ScrollPanel` can drop its persistent
    /// `viewport_width` and re-measure honestly. Without this, the
    /// `auto_width` reset in `PerspectiveViewer` rebounds immediately as
    /// the ScrollPanel republishes its stale cached width.
    pub on_dimensions_reset: Rc<PubSub<()>>,

    /// State
    pub session: Session,
    pub renderer: Renderer,
    pub presentation: Presentation,
    pub workspace: Workspace,
}

impl PartialEq for SettingsPanelProps {
    fn eq(&self, rhs: &Self) -> bool {
        self.is_debug == rhs.is_debug
            && self.is_empty == rhs.is_empty
            && self.error == rhs.error
            && self.can_reconnect == rhs.can_reconnect
            && self.available_plugins == rhs.available_plugins
            && self.selected_tab == rhs.selected_tab
            && self.auto_width == rhs.auto_width
            && self.session == rhs.session
            && self.renderer == rhs.renderer
            && self.presentation == rhs.presentation
    }
}

#[derive(Debug, PartialEq, Clone, Copy, Default)]
pub enum SelectedTab {
    #[default]
    Query,
    Plugin,
    Debug,
}

/// The active panel's engines.
#[derive(Clone, PartialEq)]
pub struct Engines {
    pub session: Session,
    pub renderer: Renderer,
}

#[derive(Clone)]
struct Panel {
    is_empty: Dyn<bool>,
    error: Dyn<Option<StatusError>>,
    can_reconnect: Dyn<bool>,
    available_plugins: Dyn<PtrEqRc<Vec<String>>>,
    selected_tab: Dyn<SelectedTab>,
    auto_width: Dyn<f64>,
    engines: Dyn<Engines>,
    presentation: Presentation,
    workspace: Workspace,
    on_close: Rc<dyn Fn()>,
    on_resize: Rc<PubSub<()>>,
    on_select_column: Rc<dyn Fn(OpenColumnSettings)>,
    on_select_tab: Rc<dyn Fn(SelectedTab)>,
    on_auto_width: Rc<dyn Fn(f64)>,
    on_dimensions_reset: Rc<PubSub<()>>,
}

/// The settings panel, as the root mounts it.
#[component]
pub fn SettingsPanel(props: Dyn<SettingsPanelProps>) -> View {
    let start = untracked(|| props.get());
    let panel = Panel {
        is_empty: field(&props, |p| p.is_empty),
        error: field(&props, |p| p.error),
        can_reconnect: field(&props, |p| p.can_reconnect),
        available_plugins: field(&props, |p| p.available_plugins),
        selected_tab: field(&props, |p| p.selected_tab),
        auto_width: field(&props, |p| p.auto_width),
        engines: field(&props, |p| Engines {
            session: p.session,
            renderer: p.renderer,
        }),
        presentation: start.presentation.clone(),
        workspace: start.workspace.clone(),
        on_close: {
            let callback = start.on_close.clone();
            Rc::new(move || callback.emit(()))
        },
        on_resize: start.on_resize.clone(),
        on_select_column: {
            let callback = start.on_select_column.clone();
            Rc::new(move |x| callback.emit(x))
        },
        on_select_tab: {
            let callback = start.on_select_tab.clone();
            Rc::new(move |x| callback.emit(x))
        },
        on_auto_width: {
            let callback = start.on_auto_width.clone();
            Rc::new(move |x| callback.emit(x))
        },
        on_dimensions_reset: start.on_dimensions_reset,
    };

    let class = {
        let panel = panel.clone();
        move || {
            if panel.error.get().is_some() && !panel.is_empty.get() {
                "sidebar_column noselect split-panel orient-vertical errored"
            } else {
                "sidebar_column noselect split-panel orient-vertical"
            }
        }
    };

    html! {
        <div id="settings_panel" class={class()}>
            <SettingsPanelView panel={panel} />
        </div>
    }
}

/// The column whose settings are open, if the active panel can show them.
fn selected_column(engines: &Engines, presentation: &Presentation) -> Option<ColumnLocator> {
    let Engines { session, renderer } = engines;
    let config = &session.store().config();
    let metadata = session.store().metadata();
    renderer.store().plugin_name();
    renderer.store().config();
    presentation
        .store()
        .open_column_settings()
        .target
        .as_ref()
        .and_then(|target| match target {
            ColumnSettingsTarget::NewExpression => Some(ColumnLocator::NewExpression),
            ColumnSettingsTarget::Column(n) => {
                let locator = classify_column(n, config, &metadata)?;
                if !matches!(locator, ColumnLocator::Table(_)) {
                    return Some(locator);
                }

                let used =
                    config.columns.iter().any(|maybe_col| {
                        maybe_col.as_ref().map(|col| col == n).unwrap_or_default()
                    }) || is_pivot_column(n, config)
                        || config.filter.iter().any(|col| col.column() == n)
                        || config.sort.iter().any(|col| &col.0 == n);

                ((used && renderer.can_render_column_styles())
                    || metadata.get_column_metadata(n).is_some())
                .then_some(locator)
            },
        })
}

/// Make `plugin_name` the active panel's plugin.
fn select_plugin(engines: &Engines, presentation: &Presentation, plugin_name: String) {
    let Engines { session, renderer } = engines;
    if session.is_errored() || renderer.failure().is_some() {
        return;
    }

    let session_metadata = session.store().metadata();
    let view_config = session.store().config();
    let resolved_plugin =
        renderer.resolve_plugin_update(&renderer.state(), &PluginUpdate::Update(plugin_name));

    let prev_metadata = renderer.metadata();
    let plugin_config = resolved_plugin
        .as_ref()
        .map(|(_, metadata)| &**metadata)
        .unwrap_or(&*prev_metadata);

    let rollup_features = session_metadata
        .get_features()
        .map(|x| x.get_group_rollup_modes())
        .unwrap();

    let group_rollups = plugin_config.get_group_rollups(&rollup_features);
    let split_rollup_features = session_metadata
        .get_features()
        .map(|x| x.get_split_rollup_modes())
        .unwrap();

    let split_rollups = plugin_config.get_split_rollups(&split_rollup_features);
    let mut update = ViewConfigUpdate {
        group_rollup_mode: group_rollups.first().cloned(),
        split_rollup_mode: split_rollups.first().cloned(),
        ..ViewConfigUpdate::default()
    };

    update.set_update_column_defaults(
        &session_metadata,
        &view_config,
        &view_config.columns,
        plugin_config,
    );

    let plugin_idx = resolved_plugin.map(|(idx, _)| idx);
    if let Ok(task) = update_plugin_and_render(session, renderer, update, plugin_idx) {
        ApiFuture::spawn(task);
    }

    presentation.set_open_column_settings(None);
}

fn tab_class(l_tab: SelectedTab, r_tab: SelectedTab) -> &'static str {
    if l_tab == r_tab {
        "settings_tab selected_tab"
    } else {
        "settings_tab"
    }
}

#[component]
fn SettingsPanelView(panel: Panel) -> View {
    let scope = Scope::current();
    let Panel {
        is_empty,
        error,
        can_reconnect,
        available_plugins,
        selected_tab,
        auto_width,
        engines,
        presentation,
        workspace,
        on_close,
        on_resize,
        on_select_column,
        on_select_tab,
        on_auto_width,
        on_dimensions_reset,
    } = panel;

    let shown_error = {
        let is_empty = is_empty.clone();
        move || {
            error
                .get()
                .filter(|_| !is_empty.get())
                .map(|error| (error, can_reconnect.get()))
        }
    };

    let on_reconnect: Rc<dyn Fn()> = Rc::new({
        let engines = engines.clone();
        let workspace = workspace.clone();
        let presentation = presentation.clone();
        move || {
            let Some(client) = untracked(|| engines.get()).session.get_client() else {
                return;
            };

            let name = client.get_name().to_owned();
            let workspace = workspace.clone();
            let presentation = presentation.clone();
            let effect = workspace.effects().guard();
            ApiFuture::spawn(async move {
                let _effect = effect;
                let _ = reconnect_client(&workspace, &presentation, &name).await;
                Ok(())
            });
        }
    });

    let selected_column = scope.memo({
        let engines = engines.clone();
        let presentation = presentation.clone();
        move || selected_column(&engines.get(), &presentation)
    });

    let empty_pick = scope.state(None::<String>);
    scope.effect({
        let is_empty = is_empty.clone();
        let empty_pick = empty_pick.clone();
        move || {
            is_empty.get();
            let empty_pick = empty_pick.clone();
            after_commit(move || empty_pick.set(None));
        }
    });

    let plugin_name = {
        let is_empty = is_empty.clone();
        let engines = engines.clone();
        let available_plugins = available_plugins.clone();
        let empty_pick = empty_pick.clone();
        move || {
            if is_empty.get() {
                empty_pick
                    .value()
                    .or_else(|| available_plugins.get().first().cloned())
            } else {
                engines.get().renderer.store().plugin_name()
            }
        }
    };

    let on_select_plugin: Rc<dyn Fn(String)> = Rc::new({
        let is_empty = is_empty.clone();
        let engines = engines.clone();
        let presentation = presentation.clone();
        move |plugin_name: String| {
            if untracked(|| is_empty.get()) {
                empty_pick.set(Some(plugin_name));
                return;
            }

            select_plugin(&untracked(|| engines.get()), &presentation, plugin_name);
        }
    });

    let set_debug = {
        let on_select_tab = on_select_tab.clone();
        let on_select_column = on_select_column.clone();
        move |_: PointerEvent| {
            on_select_tab(SelectedTab::Debug);
            on_select_column(OpenColumnSettings::default())
        }
    };

    let set_plugin = {
        let on_select_tab = on_select_tab.clone();
        let on_select_column = on_select_column.clone();
        move |_: PointerEvent| {
            on_select_tab(SelectedTab::Plugin);
            on_select_column(OpenColumnSettings::default())
        }
    };

    let set_query = move |_: PointerEvent| on_select_tab(SelectedTab::Query);
    let query_class = {
        let selected_tab = selected_tab.clone();
        move || tab_class(selected_tab.get(), SelectedTab::Query)
    };

    let plugin_class = {
        let selected_tab = selected_tab.clone();
        move || tab_class(selected_tab.get(), SelectedTab::Plugin)
    };

    let debug_class = {
        let selected_tab = selected_tab.clone();
        move || tab_class(selected_tab.get(), SelectedTab::Debug)
    };

    let has_close = {
        let selected_column = selected_column.clone();
        move || selected_column.get().is_none()
    };

    let is_query = {
        let selected_tab = selected_tab.clone();
        move || selected_tab.get() == SelectedTab::Query
    };

    let is_plugin = move || selected_tab.get() == SelectedTab::Plugin;
    let width = auto_width.clone();
    let column = Dyn::new(move || selected_column.get());
    html! {
        if has_close() {
            <SidebarCloseButton
                id={"settings_close_button".to_owned()}
                on_close_sidebar={on_close.clone()}
            />
        }
        <PluginSelector
            plugin_name={plugin_name}
            available_plugins={available_plugins}
            on_select_plugin={on_select_plugin.clone()}
        />
        <div id="settings_tab_bar" class="settings_tab_bar_scroll_offset">
            <div id="query_tabbar_tab" onpointerdown={set_query} class={query_class()} />
            <div id="plugin_tabbar_tab" onpointerdown={set_plugin} class={plugin_class()} />
            <div id="debug_tabbar_tab" onpointerdown={set_debug} class={debug_class()} />
        </div>
        match shown_error() {
            Some((error, can_reconnect)) => {
                <ErrorDialog
                    id={"settings_panel_error".to_owned()}
                    error={error}
                    on_reconnect?={can_reconnect.then(|| on_reconnect.clone())}
                />
            }
            None => {}
        }
        if is_empty.get() {
            <EmptyPlaceholder />
        } else if is_query() {
            <ColumnSelector
                on_resize={on_resize.clone()}
                on_open_expr_panel={on_select_column.clone()}
                selected_column={column.clone()}
                presentation={presentation.clone()}
                engines={engines.clone()}
                workspace={workspace.clone()}
                auto_width={auto_width.clone()}
                on_auto_width={on_auto_width.clone()}
                on_dimensions_reset={on_dimensions_reset.clone()}
            />
        } else if is_plugin() {
            <PluginTab presentation={presentation.clone()} engines={engines.clone()} />
        } else {
            <DebugPanel
                presentation={presentation.clone()}
                engines={engines.clone()}
                workspace={workspace.clone()}
                initial_width={auto_width.clone()}
                on_auto_width={on_auto_width.clone()}
            />
        }
        <div style={format!("width:{}px", width.get())} class={"scroll-panel-auto-width"} />
    }
}
