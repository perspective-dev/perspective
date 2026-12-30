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

mod element;
mod rows_counter;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use perspective_ui::{
    Dyn, ListenOptions, NodeRef, Scope, View, after_commit, component, html, untracked,
};
use wasm_bindgen::JsCast;
use web_sys::*;

use self::element::TAB_SHEET;
pub(crate) use self::element::TAB_TAG;
use crate::components::main_panel::panel_tab::rows_counter::RowsCounter;
use crate::queries::WorkspaceStatus;
use crate::session::{Session, ViewStats};
use crate::utils::{Callback, Subscription, create_scoped_element, element_registry};

/// What a panel's titlebar tab shows. The host is a `<perspective-viewer-tab>`
/// custom element mounted in the viewer's **light DOM** and forwarded into its
/// `<regular-layout-frame>` titlebar via a `<slot name="tab-{id}" slot="tab">`
/// (rendered by `MainPanel`); the tab's *contents* live in the host's
/// **ShadowRoot**, whose `adoptedStyleSheets` carry the structure CSS.
#[derive(Clone, PartialEq)]
pub struct PanelTabProps {
    /// The panel id. The tab is assigned to `slot="tab-{panel_id}"`.
    pub panel_id: String,

    /// The panel's title; falls back to the id when `None`.
    pub title: Option<String>,

    /// This panel's own `Session`, whose `stats_changed` the tab subscribes
    /// to directly so a stats tick re-renders only this tab.
    pub session: Session,

    /// This panel's effective theme, reflected onto the host's `theme`
    /// attribute.
    pub theme: Option<String>,

    /// `true` when this is the active panel.
    pub active: bool,

    /// `true` when this panel is the front tab of its stack, or a lone panel.
    pub visible: bool,

    /// The workspace status this tab shows in place of its drag indicator.
    pub status: Option<WorkspaceStatus>,

    /// `true` when this panel is errored.
    pub errored: bool,

    /// `true` when this panel is a master (filter-source) panel.
    pub is_master: bool,

    /// `true` when this is the host viewer's only panel.
    pub single: bool,

    /// `false` while this panel's close is in flight.
    pub closable: bool,

    /// `true` when the settings sidebar is open.
    pub is_settings_open: bool,

    /// `true` while this panel's close awaits its layout commit.
    pub closing: bool,

    /// `false` for a lone panel, which suppresses the tab rearrange-drag.
    pub draggable: bool,
}

/// What a tab asks of the panel which owns it.
#[derive(Clone)]
pub struct PanelTabCallbacks {
    /// Open the workspace panel, fired from the tab's status icon.
    pub on_open_workspace: Rc<dyn Fn()>,

    /// Select this panel in the layout.
    pub on_select: Rc<dyn Fn(String)>,

    /// Remove this panel from the layout.
    pub on_close: Rc<dyn Fn(String)>,

    /// Open the settings sidebar targeting this panel.
    pub on_open_settings: Rc<dyn Fn(String)>,

    /// Open the panel context menu at `(client_x, client_y)`.
    pub on_context_menu: Rc<dyn Fn(String, f64, f64)>,

    /// Commit a new title for this panel; `None` clears it.
    pub on_rename: Rc<dyn Fn(String, Option<String>)>,
}

/// Max gap (ms) between two tab pointerdowns to count as a double-click.
const DBLCLICK_MS: f64 = 400.0;

pub enum PanelTabMsg {
    /// A pointerdown on the tab host. Selects the panel; and when it's the
    /// second within [`DBLCLICK_MS`], enters title-edit mode.
    PointerDown(f64),
    Close,

    /// The tab's open-settings button (shown while the settings sidebar is
    /// closed, in the close button's place).
    OpenSettings,
    ContextMenu(f64, f64),

    /// Track the live `<input>` value while editing (drives the auto-sizer).
    EditInput(String),

    /// Commit the edited title to the panel's session (blur / Enter).
    CommitEdit,

    /// Abandon the edit, restoring the previous title (Escape).
    CancelEdit,

    /// This panel's `Session::stats_changed` fired; re-read the stats.
    StatsChanged,

    /// The tab became visible or hidden, or its session changed.
    Armed(Option<ViewStats>),
}

#[derive(Clone, Default, PartialEq, perspective_ui::Store)]
struct Model {
    /// `true` while the title is being edited (renders an `<input>`).
    editing: bool,

    /// Live edited value; controls the `<input>` and the auto-sizer width.
    edit_value: String,

    /// This panel's `Table`/`View` dimensions, rendered as the `RowsCounter`
    /// after the title.
    stats: Option<ViewStats>,
}

fn slot_name(panel_id: &str) -> String {
    format!("tab-{}", panel_id)
}

/// Reflect `active`/`visible`/`single` onto the host, which the shadow CSS
/// keys off.
fn sync_class(host: &HtmlElement, tab: &PanelTabProps) {
    let mut class = Vec::with_capacity(5);
    if tab.active {
        class.push("active");
    }

    if !tab.is_settings_open {
        class.push("settings-closed");
    }

    if tab.visible {
        class.push("visible");
    }

    if tab.closing {
        class.push("closing");
    }

    class.push(if tab.single { "single" } else { "multi" });
    let class = class.join(" ");
    if host.get_attribute("class").as_ref() != Some(&class) {
        let _ = host.set_attribute("class", &class);
    }
}

/// A panel's titlebar tab.
#[component]
pub fn PanelTab(
    viewer: HtmlElement,
    panel_id: String,
    tab: Dyn<PanelTabProps>,
    callbacks: PanelTabCallbacks,
) -> View {
    let scope = Scope::current();
    let host: HtmlElement =
        create_scoped_element(TAB_TAG, &element_registry(&viewer)).unchecked_into();

    host.set_attribute("part", "tab").unwrap();
    host.set_attribute("slot", &slot_name(&panel_id)).unwrap();
    let init = ShadowRootInit::new(ShadowRootMode::Open);
    let shadow_root = host
        .shadow_root()
        .unwrap_or_else(|| host.attach_shadow(&init).unwrap())
        .unchecked_into::<Element>();

    TAB_SHEET.adopt(&shadow_root);
    let last_pointerdown = Cell::new(f64::NEG_INFINITY);
    let input_ref = NodeRef::default();
    let (model, link) = scope.reducer(Model::default(), {
        let tab = tab.clone();
        let id = panel_id.clone();
        let callbacks = callbacks.clone();
        let input_ref = input_ref.clone();
        move |model: &Model, msg, _| {
            let id = id.clone();
            match msg {
                PanelTabMsg::PointerDown(ts) => {
                    (callbacks.on_select)(id);
                    let is_double = ts - last_pointerdown.get() <= DBLCLICK_MS;
                    last_pointerdown.set(ts);
                    if !is_double || model.editing {
                        return model.clone();
                    }

                    let input_ref = input_ref.clone();
                    after_commit(move || {
                        if let Some(input) = input_ref.cast::<HtmlInputElement>() {
                            let _ = input.focus();
                            input.select();
                        }
                    });

                    Model {
                        editing: true,
                        edit_value: untracked(|| tab.get().title).unwrap_or_default(),
                        stats: model.stats.clone(),
                    }
                },
                PanelTabMsg::Close => {
                    (callbacks.on_close)(id);
                    model.clone()
                },
                PanelTabMsg::OpenSettings => {
                    (callbacks.on_open_settings)(id);
                    model.clone()
                },
                PanelTabMsg::ContextMenu(x, y) => {
                    (callbacks.on_context_menu)(id, x, y);
                    model.clone()
                },
                PanelTabMsg::EditInput(value) => Model {
                    edit_value: value,
                    ..model.clone()
                },
                PanelTabMsg::CommitEdit => {
                    if !model.editing {
                        return model.clone();
                    }

                    let value = model.edit_value.trim();
                    let title = (!value.is_empty()).then(|| value.to_owned());
                    (callbacks.on_rename)(id, title);
                    Model {
                        editing: false,
                        ..model.clone()
                    }
                },
                PanelTabMsg::CancelEdit => Model {
                    editing: false,
                    ..model.clone()
                },
                PanelTabMsg::StatsChanged => Model {
                    stats: untracked(|| tab.get().session.get_table_stats()),
                    ..model.clone()
                },
                PanelTabMsg::Armed(stats) => Model {
                    stats,
                    ..model.clone()
                },
            }
        }
    });

    let draggable = Rc::new(Cell::new(untracked(|| tab.get().draggable)));
    scope.listen_on(host.as_ref(), "pointerdown", ListenOptions::default(), {
        let draggable = draggable.clone();
        let link = link.clone();
        move |event: PointerEvent| {
            if !draggable.get() {
                event.stop_propagation();
                event.prevent_default();
            }

            let ts = event.unchecked_ref::<Event>().time_stamp();
            link.send(PanelTabMsg::PointerDown(ts));
        }
    });

    scope.listen_on(host.as_ref(), "contextmenu", ListenOptions::default(), {
        let link = link.clone();
        move |event: MouseEvent| {
            if event.shift_key() {
                return;
            }

            event.prevent_default();
            event.stop_propagation();
            link.send(PanelTabMsg::ContextMenu(event.client_x(), event.client_y()));
        }
    });

    let armed: RefCell<Option<(Session, Subscription)>> = RefCell::default();
    scope.effect({
        let tab = tab.clone();
        let link = link.clone();
        move || {
            let PanelTabProps {
                visible, session, ..
            } = tab.get();

            let mut armed = armed.borrow_mut();
            if !visible {
                if armed.take().is_some() {
                    let link = link.clone();
                    after_commit(move || link.send(PanelTabMsg::Armed(None)));
                }
            } else if armed.as_ref().is_none_or(|(x, _)| *x != session) {
                let cb = Callback::from({
                    let link = link.clone();
                    move |_: ()| link.send(PanelTabMsg::StatsChanged)
                });

                let sub = session.stats_changed.add_notify_listener(&cb);
                let stats = session.get_table_stats();
                *armed = Some((session, sub));
                let link = link.clone();
                after_commit(move || link.send(PanelTabMsg::Armed(stats)));
            }
        }
    });

    scope.effect({
        let tab = tab.clone();
        let host = host.clone();
        let viewer = viewer.clone();
        let stamped_theme: RefCell<Option<Option<String>>> = RefCell::default();
        move || {
            let tab = tab.get();
            draggable.set(tab.draggable);
            sync_class(&host, &tab);
            if stamped_theme.borrow().as_ref() != Some(&tab.theme) {
                match &tab.theme {
                    Some(theme) => {
                        let _ = host.set_attribute("theme", theme);
                    },
                    None => {
                        let _ = host.remove_attribute("theme");
                    },
                }

                *stamped_theme.borrow_mut() = Some(tab.theme);
            }

            if !host.is_connected() {
                let _ = viewer.append_child(&host);
            }
        }
    });

    scope.on_cleanup({
        move || {
            if host.is_connected() {
                let _ = viewer.remove_child(&host);
            }
        }
    });

    let on_close = {
        let link = link.clone();
        move |e: PointerEvent| {
            e.stop_propagation();
            link.send(PanelTabMsg::Close);
        }
    };

    let on_open_settings = {
        let link = link.clone();
        move |e: PointerEvent| {
            e.stop_propagation();
            link.send(PanelTabMsg::OpenSettings);
        }
    };

    let on_open_workspace = {
        let on_open_workspace = callbacks.on_open_workspace.clone();
        move |e: PointerEvent| {
            e.stop_propagation();
            on_open_workspace();
        }
    };

    let status = {
        let tab = tab.clone();
        move || tab.get().status.map(|x| x.state.class_name())
    };

    let caret = {
        let tab = tab.clone();
        move || {
            if tab.get().errored {
                "psp-tab-caret errored"
            } else {
                "psp-tab-caret"
            }
        }
    };

    let titles = {
        let tab = tab.clone();
        let model = model.clone();
        move || {
            let title = tab.get().title.filter(|t| !t.is_empty());
            Some((model.editing(), title))
        }
    };

    let title_view = {
        let model = model.clone();
        move |editing: bool, title: Option<String>| {
            if editing {
                edit_view(&model, &link, &input_ref)
            } else {
                match title {
                    Some(title) => html! { <span class="psp-tab-title">{ title.clone() }</span> },
                    None => {
                        let panel_id = panel_id.clone();
                        html! {
                            <span class="psp-tab-title placeholder">{ panel_id.clone() }</span>
                        }
                    },
                }
            }
        }
    };

    let visible = {
        let tab = tab.clone();
        move || tab.get().visible
    };

    let is_master = {
        let tab = tab.clone();
        move || tab.get().is_master
    };

    let is_settings_closed = {
        let tab = tab.clone();
        move || !tab.get().is_settings_open
    };

    let closable = move || tab.get().closable;
    let stats = move || model.stats();
    let content = html! {
        for state in status() {
            <span
                onpointerdown={on_open_workspace.clone()}
                class={format!("psp-tab-status {state}")}
            />
            <span class={format!("psp-tab-status-updating {state}")} />
        }
        if status().is_none() {
            <span class={caret()} />
        }
        for (editing, title) in titles() {
            {..title_view(editing, title)}
        }
        if visible() {
            <RowsCounter stats={stats.clone()} />
        }
        if is_master() {
            <span class="psp-tab-master" />
        }
        if is_settings_closed() {
            <button onpointerdown={on_open_settings.clone()} class="psp-tab-settings" />
        } else if closable() {
            <button onpointerdown={on_close.clone()} class="psp-tab-close" />
        }
    };

    let _ = shadow_root.append_child(content.node());
    View::default()
}

/// The title as an input which sizes itself to its text.
fn edit_view(
    model: &perspective_ui::Store<Model>,
    link: &perspective_ui::Dispatch<PanelTabMsg>,
    input_ref: &NodeRef,
) -> View {
    let oninput = {
        let link = link.clone();
        move |e: InputEvent| {
            let value = e
                .target()
                .map(|t| t.unchecked_into::<HtmlInputElement>().value())
                .unwrap_or_default();

            link.send(PanelTabMsg::EditInput(value));
        }
    };

    let onblur = {
        let link = link.clone();
        move |_: FocusEvent| link.send(PanelTabMsg::CommitEdit)
    };

    let onkeydown = {
        let link = link.clone();
        move |e: KeyboardEvent| match e.key().as_str() {
            "Enter" => link.send(PanelTabMsg::CommitEdit),
            "Escape" => link.send(PanelTabMsg::CancelEdit),
            _ => {},
        }
    };

    let onpointerdown = |e: PointerEvent| e.stop_propagation();
    let sized = model.clone();
    let value = model.clone();
    html! {
        <label data-value={sized.edit_value()} class={"psp-tab-title input-sizer"}>
            <input
                ref={input_ref.clone()}
                prop:value={value.edit_value()}
                oninput={oninput}
                onblur={onblur}
                onkeydown={onkeydown}
                onpointerdown={onpointerdown}
            />
        </label>
    }
}
