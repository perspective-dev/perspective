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

//! The column's name, editable for expression and window columns.

use std::rc::Rc;

use perspective_ui::{Dyn, NodeRef, View, component, html, untracked};
use wasm_bindgen::JsCast;
use web_sys::{Event, FocusEvent, HtmlInputElement, InputEvent, KeyboardEvent, MouseEvent};

use crate::components::columns::column_views::TypeIcon;
use crate::session::SessionMetadataRc;

#[derive(Clone, PartialEq)]
pub struct Header {
    pub icon_type: String,
    pub editable: bool,

    /// The owner's draft.
    pub value: Option<String>,

    /// The saved name the draft is measured against.
    pub initial_value: Option<String>,
    pub placeholder: Rc<String>,
    pub metadata: SessionMetadataRc,
}

impl Header {
    fn split_placeholder(&self) -> String {
        let split = self
            .placeholder
            .split_once('\n')
            .map(|(a, _)| a)
            .unwrap_or(&*self.placeholder);

        match split.char_indices().nth(25) {
            None => split.to_string(),
            Some((idx, _)) => split[..idx].to_owned(),
        }
    }

    fn is_valid(&self, value: &Option<String>) -> bool {
        let Some(value) = value else {
            return true;
        };

        if *value == self.split_placeholder() || Some(value) == self.initial_value.as_ref() {
            return true;
        }

        let Some(table_columns) = self.metadata.get_table_columns() else {
            return true;
        };

        !table_columns
            .iter()
            .chain(self.metadata.get_expression_columns())
            .chain(self.metadata.get_window_columns())
            .any(|x| x == value)
    }
}

#[component]
pub fn EditableHeader(header: Dyn<Header>, on_change: Rc<dyn Fn(Option<String>, bool)>) -> View {
    let input = NodeRef::default();
    let on_value: Rc<dyn Fn(Event)> = Rc::new({
        let header = header.clone();
        move |event: Event| {
            let Some(value) = event
                .target()
                .map(|x| x.unchecked_into::<HtmlInputElement>().value())
            else {
                return;
            };

            let value = (!value.is_empty()).then_some(value);
            let valid = untracked(|| header.get().is_valid(&value));
            on_change(value, valid);
        }
    });

    let class = {
        let header = header.clone();
        move || {
            let header = header.get();
            let mut class = "sidebar_header_contents".to_owned();
            if header.editable {
                class.push_str(" editable");
            }

            if !header.is_valid(&header.value) {
                class.push_str(" invalid");
            }

            if header.value != header.initial_value {
                class.push_str(" edited");
            }

            class
        }
    };

    let icon = {
        let header = header.clone();
        move || header.get().icon_type
    };

    let disabled = header.clone();
    let value = header.clone();
    let placeholder = header;
    html! {
        <div
            onclick={
                let input = input.clone();
                move |_: MouseEvent| {
                    if let Some(input) = input.cast::<HtmlInputElement>() {
                        let _ = input.focus();
                    }
                }
            }
            class={class()}
        >
            <TypeIcon ty={icon} />
            <input
                ref={input}
                type="search"
                placeholder={placeholder.get().split_placeholder()}
                onblur={
                    let on_value = on_value.clone();
                    move |event: FocusEvent| on_value(event.unchecked_into())
                }
                onkeyup={
                    let on_value = on_value.clone();
                    move |event: KeyboardEvent| on_value(event.unchecked_into())
                }
                oninput={
                    let on_value = on_value.clone();
                    move |event: InputEvent| on_value(event.unchecked_into())
                }
                prop:value={value.get().value.unwrap_or_default()}
                disabled={(!disabled.get().editable).then_some("disabled")}
                class={"sidebar_header_title"}
            />
        </div>
    }
}
