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

//! The column settings drawer's frame and tab bar.

use std::rc::Rc;

use perspective_ui::{
    Children, Dyn, NodeRef, Scope, View, after_commit, component, html, untracked,
};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::{HtmlElement, MouseEvent};

use crate::js::{ResizeObserver, ResizeObserverEntry};
use crate::ui::form::intl_label::{intl_content_style, intl_slug};
use crate::ui::widgets::SidebarCloseButton;

/// Observes the sidebar's width while no width override applies, for as
/// long as the calling scope lives.
fn observe_width(elem: &NodeRef, width_override: Dyn<Option<i32>>, on_auto_width: Rc<dyn Fn(f64)>) {
    let closure = Closure::<dyn FnMut(js_sys::Array)>::new(move |entries: js_sys::Array| {
        if untracked(|| width_override.get()).is_none() {
            for entry in entries.iter() {
                let entry: ResizeObserverEntry = entry.unchecked_into();
                on_auto_width(entry.content_rect().width());
            }
        }
    });

    let observer = Rc::new(ResizeObserver::new(closure.as_ref().unchecked_ref()));
    let observed = Rc::new(std::cell::RefCell::new(None::<HtmlElement>));
    after_commit({
        let elem = elem.clone();
        let observer = observer.clone();
        let observed = observed.clone();
        move || {
            if let Some(elem) = elem.cast::<HtmlElement>() {
                observer.observe(&elem);
                *observed.borrow_mut() = Some(elem);
            }
        }
    });

    Scope::current().on_cleanup(move || {
        if let Some(elem) = observed.borrow_mut().take() {
            observer.unobserve(&elem);
        }

        drop(closure);
    });
}

/// Sidebars are designed to live in a split panel.
#[component]
pub fn Sidebar(
    id_prefix: &'static str,
    on_close: Rc<dyn Fn()>,
    width_override: Dyn<Option<i32>>,
    auto_width: Dyn<f64>,
    on_auto_width: Rc<dyn Fn(f64)>,
    is_pinned: Dyn<bool>,
    on_toggle_pin: Rc<dyn Fn()>,
    header: Rc<dyn Fn() -> View>,
    children: Option<Children>,
) -> View {
    let children = children.unwrap_or_default();

    let elem = NodeRef::default();
    observe_width(&elem, width_override.clone(), on_auto_width);
    let title = is_pinned.clone();
    let header = header();
    html! {
        <SidebarCloseButton
            id={format!("{id_prefix}_close_button")}
            on_close_sidebar={on_close.clone()}
        />
        <div id={format!("{id_prefix}_sidebar")} ref={elem} class={"sidebar_column"}>
            <div class="sidebar_header">
                {..header}
                <span
                    id={format!("{id_prefix}_pin_button")}
                    title={if title.get() { "Unpin" } else { "Pin" }}
                    onclick={
                        let on_toggle_pin = on_toggle_pin.clone();
                        move |_: MouseEvent| on_toggle_pin()
                    }
                    class={if is_pinned.get() {
                        "sidebar_pin_button is-pinned"
                    } else {
                        "sidebar_pin_button"
                    }}
                />
            </div>
            <div id={format!("{id_prefix}_border")} class={"sidebar_border"} />
            {..children}
            <div
                style={
                    let width = if width_override.get().is_none() {
                        auto_width.get()
                    } else {
                        0.0
                    };

                    format!("min-width: 200px; width: {width}px")
                }
                class={"sidebar-auto-width"}
            />
        </div>
    }
}

#[component]
pub fn TabList(
    tabs: Dyn<Vec<String>>,
    selected: Dyn<usize>,
    on_select: Rc<dyn Fn(usize)>,
    children: Option<Children>,
) -> View {
    let children = children.unwrap_or_default();

    let shown = tabs.clone();
    html! {
        <div id="settings_tab_bar">
            for title in shown.get() {
                {..tab(title, &tabs, &selected, &on_select)}
            }
        </div>
        <div id="format-tab" class="tab-content scrollable">{..children}</div>
    }
}

fn tab(
    title: String,
    tabs: &Dyn<Vec<String>>,
    selected: &Dyn<usize>,
    on_select: &Rc<dyn Fn(usize)>,
) -> View {
    let index = {
        let tabs = tabs.clone();
        let title = title.clone();
        move || {
            untracked(|| tabs.get())
                .iter()
                .position(|x| *x == title)
                .unwrap_or_default()
        }
    };

    let selected = selected.clone();
    let on_select = on_select.clone();
    let style = intl_content_style(&format!("{}-tab", intl_slug(&title)));
    let shown = index.clone();
    html! {
        <span
            onclick={
                let on_select = on_select.clone();
                move |_: MouseEvent| on_select(index())
            }
            class={if selected.get() == shown() {
                "settings_tab selected_tab"
            } else {
                "settings_tab"
            }}
        >
            <div id={title.clone()} style={style.clone()} class={"tab-title"} />
            <div class="tab-border" />
        </span>
    }
}
