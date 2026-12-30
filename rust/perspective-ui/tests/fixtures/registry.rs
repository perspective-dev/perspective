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

//! F15: a custom element tag in a template mounted under a private element
//! registry.

use perspective_ui::{Portal, Root, Sheet, State, Store, Value, html, mount};
use wasm_bindgen::prelude::*;
use web_sys::Node;

static PLAIN: Sheet = Sheet::new("");

#[wasm_bindgen]
pub struct RegistryFixture {
    label: State<String>,
    _root: Root,
}

#[wasm_bindgen]
impl RegistryFixture {
    #[wasm_bindgen(constructor)]
    pub fn new(target: &Node) -> RegistryFixture {
        let label = Store::new(Value("first".to_owned()));
        let root = mount(target, {
            let label = label.clone();
            move || {
                html! {
                    <x-probe class="probe">
                        <span class="label">{ label.value() }</span>
                    </x-probe>
                }
            }
        });

        RegistryFixture { label, _root: root }
    }

    pub fn in_portal(target: &Node, layer: &Node) -> RegistryFixture {
        let label = Store::new(Value("first".to_owned()));
        let root = mount(target, {
            let label = label.clone();
            let layer = layer.clone();
            move || {
                html! {
                    <Portal mount={layer} sheet={ &PLAIN }>
                        <x-probe class="probe">
                            <span class="label">{ label.value() }</span>
                        </x-probe>
                    </Portal>
                }
            }
        });

        RegistryFixture { label, _root: root }
    }

    pub fn set_label(&self, label: String) {
        self.label.set(label);
    }
}
