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

//! The workspace drawer: its split panel, and the panel's tabs, for the
//! tables, the workspace config as JSON, and the agent chat.

use std::rc::Rc;

use perspective_ui::{Dyn, Scope, View, component, html, untracked};
use web_sys::{MouseEvent, PointerEvent};

use super::WorkspaceTab;
use super::tables_tab::TablesTab;
use crate::components::editors::json_panel::{JsonPanel, JsonSource};
use crate::components::view_label::ViewLabels;
use crate::queries::WorkspaceStatus;
use crate::tasks::WorkspaceHost;
use crate::ui::containers::split_panel::SplitPanes;
use crate::ui::reducer::field;
use crate::ui::widgets::SidebarCloseButton;
#[cfg(feature = "llm-agent")]
use crate::utils::AddListener;
use crate::utils::Callback;

#[derive(Clone)]
pub struct WorkspaceDrawerProps {
    pub host: WorkspaceHost,
    pub status: WorkspaceStatus,
    pub selected_tab: WorkspaceTab,
    pub is_pinned: bool,

    /// The panels with a `Table`, listed as each `Client`'s Views.
    pub panels: ViewLabels,

    /// The active panel's id, while the settings panel is open.
    pub active_panel: Option<String>,
    pub size: Option<i32>,
    pub on_close: Callback<()>,
    pub on_toggle_pin: Callback<()>,
    pub on_select_tab: Callback<WorkspaceTab>,
    pub on_close_panel: Callback<String>,
    pub on_activate_panel: Callback<String>,
    pub on_reset: Callback<()>,
    pub on_resize: Callback<(i32, i32)>,
    pub on_resize_finished: Callback<()>,
}

impl PartialEq for WorkspaceDrawerProps {
    fn eq(&self, rhs: &Self) -> bool {
        self.status == rhs.status
            && self.selected_tab == rhs.selected_tab
            && self.is_pinned == rhs.is_pinned
            && self.panels == rhs.panels
            && self.active_panel == rhs.active_panel
            && self.size == rhs.size
    }
}

fn emitter<T: 'static>(callback: Callback<T>) -> Rc<dyn Fn(T)> {
    Rc::new(move |x| callback.emit(x))
}

fn action(callback: Callback<()>) -> Rc<dyn Fn()> {
    Rc::new(move || callback.emit(()))
}

/// The workspace drawer, as the root mounts it.
#[component]
pub fn WorkspaceDrawer(props: Dyn<WorkspaceDrawerProps>) -> View {
    let start = untracked(|| props.get());
    let is_pinned = field(&props, |p| p.is_pinned);
    let drawer = Drawer {
        host: start.host.clone(),
        status: field(&props, |p| p.status),
        selected_tab: field(&props, |p| p.selected_tab),
        is_pinned: is_pinned.clone(),
        panels: field(&props, |p| p.panels),
        active_panel: field(&props, |p| p.active_panel),
        size: field(&props, |p| p.size),
        actions: Actions {
            close: action(start.on_close.clone()),
            toggle_pin: action(start.on_toggle_pin.clone()),
            select_tab: emitter(start.on_select_tab.clone()),
            close_panel: emitter(start.on_close_panel.clone()),
            activate_panel: emitter(start.on_activate_panel.clone()),
            reset: action(start.on_reset.clone()),
            resize: {
                let callback = start.on_resize.clone();
                Rc::new(move |x, y| callback.emit((x, y)))
            },
            resize_finished: action(start.on_resize_finished),
        },
    };

    let class = move || {
        if is_pinned.get() {
            "split-panel pinned"
        } else {
            "split-panel"
        }
    };

    html! {
        <div id="workspace_drawer" class={class()}>
            {..build(drawer)}
        </div>
    }
}

#[derive(Clone)]
struct Actions {
    close: Rc<dyn Fn()>,
    toggle_pin: Rc<dyn Fn()>,
    select_tab: Rc<dyn Fn(WorkspaceTab)>,
    close_panel: Rc<dyn Fn(String)>,
    activate_panel: Rc<dyn Fn(String)>,
    reset: Rc<dyn Fn()>,
    resize: Rc<dyn Fn(i32, i32)>,
    resize_finished: Rc<dyn Fn()>,
}

#[derive(Clone)]
struct Drawer {
    host: WorkspaceHost,
    status: Dyn<WorkspaceStatus>,
    selected_tab: Dyn<WorkspaceTab>,
    is_pinned: Dyn<bool>,
    panels: Dyn<ViewLabels>,
    active_panel: Dyn<Option<String>>,
    size: Dyn<Option<i32>>,
    actions: Actions,
}

fn build(drawer: Drawer) -> View {
    let pane: Rc<dyn Fn() -> View> = Rc::new({
        let drawer = drawer.clone();
        move || html! { <WorkspacePanel drawer={drawer.clone()} /> }
    });

    let Actions {
        reset,
        resize,
        resize_finished,
        ..
    } = drawer.actions.clone();

    html! {
        <SplitPanes
            deferred={drawer.is_pinned.clone()}
            size={drawer.size}
            on_reset={reset.clone()}
            on_resize={resize.clone()}
            on_resize_finished={resize_finished.clone()}
            first={pane.clone()}
        />
    }
}

#[component]
fn WorkspacePanel(drawer: Drawer) -> View {
    let scope = Scope::current();

    #[cfg(feature = "llm-agent")]
    let has_chat = {
        let agent = drawer.host.presentation.agent.clone();
        let has_chat = scope.state(agent.is_configured());
        let sub = agent.on_update.add_listener({
            let agent = agent.clone();
            let has_chat = has_chat.clone();
            move |()| has_chat.set(agent.is_configured())
        });

        scope.on_cleanup(move || drop(sub));
        Dyn::new(move || has_chat.value())
    };

    #[cfg(not(feature = "llm-agent"))]
    let has_chat = {
        let _ = scope;
        Dyn::constant(false)
    };

    let selected = Dyn::new({
        let tab = drawer.selected_tab.clone();
        let has_chat = has_chat.clone();
        move || match tab.get() {
            WorkspaceTab::Chat if !has_chat.get() => WorkspaceTab::Tables,
            tab => tab,
        }
    });

    let Actions {
        close,
        toggle_pin,
        select_tab,
        ..
    } = drawer.actions.clone();

    let tab = {
        let selected = selected.clone();
        move |tab: WorkspaceTab, id: &'static str| {
            let selected = selected.clone();
            let select_tab = select_tab.clone();
            html! {
                <div
                    id={id}
                    onpointerdown={
                        let select_tab = select_tab.clone();
                        move |_: PointerEvent| select_tab(tab)
                    }
                    class={if selected.get() == tab {
                        "settings_tab selected_tab"
                    } else {
                        "settings_tab"
                    }}
                />
            }
        }
    };

    let is_pinned = drawer.is_pinned.clone();
    html! {
        <SidebarCloseButton
            id={"workspace_close_button".to_owned()}
            on_close_sidebar={close.clone()}
        />
        <div id="workspace_panel" class="sidebar_column noselect">
            <div id="workspace_panel_header">
                <span
                    id="workspace_pin_button"
                    title={if is_pinned.get() { "Unpin" } else { "Pin" }}
                    onclick={
                        let toggle_pin = toggle_pin.clone();
                        move |_: MouseEvent| toggle_pin()
                    }
                    class={if is_pinned.get() {
                        "sidebar_pin_button is-pinned"
                    } else {
                        "sidebar_pin_button"
                    }}
                />
            </div>
            <div id="workspace_panel_divider" />
            <div id="workspace_tab_bar">
                {..tab(WorkspaceTab::Tables, "workspace_tables_tab")}
                {..tab(WorkspaceTab::Json, "workspace_json_tab")}
                if has_chat.get() {
                    {..tab(WorkspaceTab::Chat, "workspace_chat_tab")}
                }
            </div>
            <WorkspaceBody drawer={drawer} selected={selected} />
        </div>
    }
}

#[component]
fn WorkspaceBody(drawer: Drawer, selected: Dyn<WorkspaceTab>) -> View {
    let Actions {
        close_panel,
        activate_panel,
        ..
    } = drawer.actions.clone();

    html! {
        match selected.get() {
            WorkspaceTab::Tables => {
                <TablesTab
                    host={drawer.host.clone()}
                    status={drawer.status.clone()}
                    panels={drawer.panels.clone()}
                    active_panel={drawer.active_panel.clone()}
                    on_close_panel={close_panel.clone()}
                    on_activate_panel={activate_panel.clone()}
                />
            }
            WorkspaceTab::Json => {
                <JsonPanel
                    id="workspace-json"
                    source={
                        let host = drawer.host.clone();
                        move || JsonSource::Workspace(host.clone())
                    }
                />
            }
            WorkspaceTab::Chat => {
                {..chat(&drawer)}
            }
        }
    }
}

#[cfg(feature = "llm-agent")]
fn chat(drawer: &Drawer) -> View {
    use super::chat_panel::ChatPanel;
    let agent = drawer.host.presentation.agent.clone();
    html! { <ChatPanel agent={agent} /> }
}

#[cfg(not(feature = "llm-agent"))]
fn chat(_drawer: &Drawer) -> View {
    View::default()
}
