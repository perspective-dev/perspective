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

//! The command-item list of a context menu.

use std::cell::RefCell;
use std::rc::Rc;

use perspective_ui::{ListenOptions, NodeRef, Scope, Value, View, after_commit, component, html};
use wasm_bindgen::JsCast;
use web_sys::{Element, Event, HtmlElement, MouseEvent, Node, ShadowRoot};

use crate::utils::{Bounds, ModalSide, apply_placement};

/// A single command row in a `ContextMenu`.
#[derive(Clone)]
pub struct MenuItem {
    pub label: String,
    pub on_select: Rc<dyn Fn()>,
    pub disabled: bool,

    /// Tooltip text, when the command declares one.
    pub title: Option<String>,
}

/// A row in a `ContextMenu`: a plain command, a non-interactive group label, or
/// a row with a hover-opened sub-menu flyout.
#[derive(Clone)]
pub enum MenuEntry {
    Item(MenuItem),
    Header(String),

    /// A rule dividing two sections of the menu.
    Separator,

    /// Arbitrary content rendered in place, whose own handlers must close
    /// the menu.
    Custom(Rc<dyn Fn() -> View>),
    Submenu {
        label: String,
        on_select: Option<Rc<dyn Fn()>>,
        entries: Rc<Vec<MenuEntry>>,
    },
}

#[component]
pub fn ContextMenu(entries: Rc<Vec<MenuEntry>>, on_close: Rc<dyn Fn()>) -> View {
    html! {
        <div class="context-menu">
            for i in 0..entries.len() {
                {..render_entry(&entries[i], &on_close)}
            }
        </div>
    }
}

fn render_entry(entry: &MenuEntry, on_close: &Rc<dyn Fn()>) -> View {
    match entry {
        MenuEntry::Item(item) => {
            let MenuItem {
                label,
                on_select,
                disabled,
                title,
            } = item.clone();

            let on_close = on_close.clone();
            let label_title = title.is_none().then(|| label.clone());
            let class = if disabled {
                "context-menu-item disabled"
            } else {
                "context-menu-item"
            };

            html! {
                <span
                    onclick={move |event: MouseEvent| {
                        event.stop_propagation();
                        if !disabled {
                            on_select();
                            on_close();
                        }
                    }}
                    title={title.clone()}
                    class={class}
                >
                    <span title={label_title.clone()} class={"context-menu-label"}>
                        { label.clone() }
                    </span>
                </span>
            }
        },
        MenuEntry::Header(label) => {
            let label = label.clone();
            html! { <span class="context-menu-header">{ label.clone() }</span> }
        },
        MenuEntry::Separator => html! { <span class="context-menu-separator" /> },
        MenuEntry::Custom(content) => content(),
        MenuEntry::Submenu {
            label,
            on_select,
            entries,
        } => {
            let label = label.clone();
            let on_select = on_select.clone();
            let entries = entries.clone();
            let on_close = on_close.clone();
            html! {
                <Submenu
                    label={label}
                    on_select?={on_select.clone()}
                    entries={entries}
                    on_close={on_close.clone()}
                />
            }
        },
    }
}

fn place_flyout(flyout: &NodeRef) -> Option<()> {
    let flyout = flyout.cast::<HtmlElement>()?;
    let row = flyout.parent_element()?;
    let anchor = Bounds::from(&row.get_bounding_client_rect());
    apply_placement(&flyout, &anchor, ModalSide::Beside);
    Some(())
}

fn scrolling_menu(flyout: &NodeRef) -> Option<Element> {
    let row = flyout.cast::<HtmlElement>()?.parent_element()?;
    match row.closest(".context-menu-submenu").ok()? {
        Some(parent) => Some(parent),
        None => Some(row.get_root_node().dyn_into::<ShadowRoot>().ok()?.host()),
    }
}

pub enum SubmenuMsg {
    Enter,
    Leave,
}

/// A hover-opened flyout row placed beside its row inside the viewport,
/// tracked through the bubbling `mouseover`/`mouseout` pair because Chrome
/// withholds `mouseenter` from listeners on a shadow root.
#[component]
fn Submenu(
    label: String,
    on_select: Option<Rc<dyn Fn()>>,
    entries: Rc<Vec<MenuEntry>>,
    on_close: Rc<dyn Fn()>,
) -> View {
    let scope = Scope::current();
    let flyout = NodeRef::default();
    let (open, link) = scope.reducer(Value(false), {
        let flyout = flyout.clone();
        let watch: RefCell<Option<Scope>> = RefCell::default();
        let scope = scope.child();
        move |open: &Value<bool>, msg, _| match msg {
            SubmenuMsg::Enter => {
                if !open.0 {
                    if watch.borrow().is_none()
                        && let Some(menu) = scrolling_menu(&flyout)
                    {
                        let child = scope.child();
                        child.listen_on(&menu, "scroll", ListenOptions::default(), {
                            let flyout = flyout.clone();
                            move |_: Event| {
                                place_flyout(&flyout);
                            }
                        });

                        *watch.borrow_mut() = Some(child);
                    }

                    let flyout = flyout.clone();
                    after_commit(move || {
                        place_flyout(&flyout);
                    });
                }

                Value(true)
            },
            SubmenuMsg::Leave => {
                let released = watch.borrow_mut().take();
                drop(released);
                Value(false)
            },
        }
    });

    let onclick = {
        let on_close = on_close.clone();
        move |event: MouseEvent| {
            event.stop_propagation();
            if let Some(on_select) = &on_select {
                on_select();
                on_close();
            }
        }
    };

    let onmouseover = {
        let link = link.clone();
        move |_: MouseEvent| link.send(SubmenuMsg::Enter)
    };

    let onmouseout = {
        let flyout = flyout.clone();
        move |event: MouseEvent| {
            let Some(item) = flyout
                .cast::<HtmlElement>()
                .and_then(|x| x.parent_element())
            else {
                return;
            };

            let related = event
                .related_target()
                .and_then(|target| target.dyn_into::<Node>().ok());

            if !related.is_some_and(|node| item.contains(Some(&node))) {
                link.send(SubmenuMsg::Leave);
            }
        }
    };

    html! {
        <span
            onclick={onclick}
            onmouseover={onmouseover}
            onmouseout={onmouseout}
            class="context-menu-item has-submenu"
        >
            <span title={label.clone()} class={"context-menu-label"}>{ label.clone() }</span>
            <div ref={flyout} class="context-menu context-menu-submenu" class:open={open.value()}>
                for i in 0..entries.len() {
                    {..render_entry(&entries[i], &on_close)}
                }
            </div>
        </span>
    }
}
