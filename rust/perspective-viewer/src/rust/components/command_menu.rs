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

//! A plugin-opened menu of custom commands: the `showCommandMenu()` surface,
//! a cursor-anchored [`ContextMenu`] in its own view that resolves when it
//! closes.

use std::cell::RefCell;
use std::rc::Rc;

use perspective_js::utils::*;
use perspective_ui::{Root, Scope, View, component, html, mount};
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

use crate::components::style::StyleSurface;
use crate::config::CommandSpec;
use crate::presentation::Presentation;
use crate::ui::context_menu::{ContextMenu, MenuEntry, MenuItem};
use crate::ui::modal::Modal;
use crate::ui::{MODAL_SLOT, session_anchor};
use crate::utils::*;

#[component]
fn CommandMenu(anchor: HtmlElement, entries: Rc<Vec<MenuEntry>>, on_close: Rc<dyn Fn()>) -> View {
    Scope::current().on_cleanup({
        let anchor = anchor.clone();
        move || anchor.remove()
    });

    html! {
        <Modal
            tag="perspective-command-menu"
            sheet={StyleSurface::ContextMenu.static_sheet()}
            target={move || Some(anchor.clone())}
            on_close={on_close.clone()}
        >
            <ContextMenu entries={entries.clone()} on_close={on_close.clone()} />
        </Modal>
    }
}

pub fn spec_entries(on_pick: &Rc<dyn Fn(String)>, specs: &[CommandSpec]) -> Vec<MenuEntry> {
    specs
        .iter()
        .filter_map(|spec| match spec {
            CommandSpec::Command {
                key,
                label,
                disabled,
                title,
                ..
            } => {
                let key = key.clone();
                let on_pick = on_pick.clone();
                Some(MenuEntry::Item(MenuItem {
                    label: label.clone(),
                    on_select: Rc::new(move || on_pick(key.clone())),
                    disabled: disabled.unwrap_or_default(),
                    title: title.clone(),
                }))
            },
            CommandSpec::Group {
                label, commands, ..
            } => {
                let entries = spec_entries(on_pick, commands);
                (!entries.is_empty()).then(|| MenuEntry::Submenu {
                    label: label.clone(),
                    on_select: None,
                    entries: Rc::new(entries),
                })
            },
        })
        .collect()
}

/// Open a menu of `commands` at viewport `(x, y)`, emitting
/// `Presentation::command_invoked` with `context` for a pick, and resolve
/// when it closes.
pub async fn show_command_menu(
    presentation: &Presentation,
    context: wasm_bindgen::JsValue,
    commands: Vec<CommandSpec>,
    x: f64,
    y: f64,
) -> ApiResult<()> {
    let host: HtmlElement = global::document().create_element("div")?.unchecked_into();

    host.set_attribute("slot", MODAL_SLOT)?;
    presentation.viewer_elem().append_child(&host)?;
    let (completion, receiver) = Completion::new();
    let root: Rc<RefCell<Option<Root>>> = Rc::default();
    let completion = Rc::new(RefCell::new(Some(completion)));
    let on_close: Rc<dyn Fn()> = {
        clone!(root, host, completion);
        Rc::new(move || {
            let mounted = root.borrow_mut().take();
            drop(mounted);
            host.remove();
            let completion = completion.borrow_mut().take();
            if let Some(completion) = completion {
                completion.resolve_after(async { Ok(()) });
            }
        })
    };

    let on_pick: Rc<dyn Fn(String)> = {
        clone!(presentation);
        Rc::new(move |key: String| {
            presentation.command_invoked.emit((key, context.clone()));
        })
    };

    let entries = Rc::new(spec_entries(&on_pick, &commands));
    let anchor = session_anchor(presentation.viewer_elem(), x, y);
    let mounted = mount(&host, move || {
        html! {
            <CommandMenu
                anchor={anchor.clone()}
                entries={entries.clone()}
                on_close={on_close.clone()}
            />
        }
    });

    *root.borrow_mut() = Some(mounted);
    receiver.await.map_err(|_| ApiError::new("Cancelled"))?
}
