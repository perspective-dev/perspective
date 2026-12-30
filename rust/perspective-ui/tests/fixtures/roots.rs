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

//! Several roots on one page, which share only a stylesheet.

use perspective_ui::{Root, Sheet, State, Store, Value, View, component, html, mount};
use wasm_bindgen::prelude::*;
use web_sys::Node;

static SHARED: Sheet = Sheet::new(".count { color: rgb(0, 128, 0); }");

#[component]
fn Counter(count: State<u32>) -> View {
    html! {
        <button
            class="add"
            onclick={
                let count = count.clone();
                move |_| count.set(count.value() + 1)
            }
        >
            "Add"
        </button>
        <span class="count">{ count.value() }</span>
        if count.value() > 0 {
            <em class="some">"some"</em>
        }
    }
}

#[wasm_bindgen]
pub struct RootsFixture {
    count: State<u32>,
    root: Option<Root>,
}

#[wasm_bindgen]
impl RootsFixture {
    #[wasm_bindgen(constructor)]
    pub fn new(target: &Node) -> RootsFixture {
        let count = Store::new(Value(0));
        SHARED.adopt(target);
        let root = mount(target, {
            let count = count.clone();
            move || html! { <Counter {count} /> }
        });

        RootsFixture {
            count,
            root: Some(root),
        }
    }

    pub fn set(&self, count: u32) {
        self.count.set(count);
    }

    pub fn unmount(&mut self) {
        self.root = None;
    }
}
