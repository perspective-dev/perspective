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

//! `if` blocks around an element which outside code holds on to.

use perspective_ui::{Root, Store, View, component, flush_sync, html, mount};
use wasm_bindgen::prelude::*;
use web_sys::Node;

#[derive(Clone, Default, PartialEq, Store)]
pub struct Panel {
    banner: bool,
    footer: bool,
    count: u32,
}

#[component]
fn Conditional(panel: Store<Panel>) -> View {
    html! {
        <div id="host">
            if panel.banner() {
                <p id="banner">"banner"</p>
            }
            <section id="layout">
                <span id="count">{ panel.count() }</span>
            </section>
            if panel.footer() {
                <p id="footer">"on"</p>
            } else {
                <p id="footer">"off"</p>
            }
            if panel.count() > 0 {
                <output id="positive">{ panel.count() }</output>
            }
        </div>
    }
}

#[wasm_bindgen]
pub struct ConditionalFixture {
    panel: Store<Panel>,
    _root: Root,
}

#[wasm_bindgen]
impl ConditionalFixture {
    #[wasm_bindgen(constructor)]
    pub fn new(target: &Node) -> ConditionalFixture {
        let panel = Store::<Panel>::default();
        let root = mount(target, {
            let panel = panel.clone();
            move || html! { <Conditional {panel} /> }
        });

        ConditionalFixture { panel, _root: root }
    }

    pub fn set(&self, banner: bool, footer: bool, count: u32) {
        self.panel.swap(Panel {
            banner,
            footer,
            count,
        });
    }

    pub fn flush(&self) {
        flush_sync();
    }
}
