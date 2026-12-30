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

//! F17: inputs whose value and checked state come from a store, one of
//! which has a handler that rejects digits.

use perspective_ui::{Root, State, Store, Value, View, component, flush_sync, html, mount};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{HtmlInputElement, InputEvent, Node};

#[component]
fn Inputs(text: State<String>, count: State<u32>) -> View {
    let on_input = {
        let text = text.clone();
        move |event: InputEvent| {
            let Some(input) = event.current_target() else {
                return;
            };

            let input = input.unchecked_into::<HtmlInputElement>();
            let typed = input.value();
            if typed.chars().any(|x| x.is_ascii_digit()) {
                input.set_value(&text.peek().0.to_lowercase());
            } else {
                text.set(typed);
            }
        }
    };

    html! {
        <input id="rejects" type="text" prop:value={ text.value().to_lowercase() } oninput={on_input} />
        <input id="silent" type="text" prop:value={ text.value().to_lowercase() } />
        <input id="check" type="checkbox" prop:checked={ count.value() > 10 } />
    }
}

#[wasm_bindgen]
pub struct InputsFixture {
    text: State<String>,
    count: State<u32>,
    _root: Root,
}

#[wasm_bindgen]
impl InputsFixture {
    #[wasm_bindgen(constructor)]
    pub fn new(target: &Node) -> InputsFixture {
        let text = Store::new(Value("abc".to_owned()));
        let count = Store::new(Value(0u32));
        let root = mount(target, {
            let text = text.clone();
            let count = count.clone();
            move || html! { <Inputs {text} {count} /> }
        });

        InputsFixture {
            text,
            count,
            _root: root,
        }
    }

    pub fn text(&self) -> String {
        self.text.peek().0.clone()
    }

    pub fn set_text(&self, text: String) {
        self.text.set(text);
        flush_sync();
    }

    pub fn set_count(&self, count: u32) {
        self.count.set(count);
        flush_sync();
    }
}
