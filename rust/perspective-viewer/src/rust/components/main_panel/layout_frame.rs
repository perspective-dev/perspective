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

use perspective_ui::{Dyn, Scope, View, component, foreign, html};
use wasm_bindgen::JsValue;
use web_sys::Element;

use crate::js::RegularLayout;
use crate::utils::{create_scoped_element, internal_registry};

/// Keep `attributes` on `element`, writing only what differs.
pub fn sync_attributes(element: &Element, attributes: Dyn<Vec<(&'static str, String)>>) {
    let element = element.clone();
    Scope::current().effect(move || {
        for (name, value) in attributes.get() {
            if element.get_attribute(name).as_ref() != Some(&value) {
                let _ = element.set_attribute(name, &value);
            }
        }
    });
}

/// One `<regular-layout-frame>` cell, forwarding the panel's plugin and tab
/// slots.
#[component]
pub fn LayoutFrame(name: String, class: Dyn<String>) -> View {
    let registry: JsValue = internal_registry();
    let element = create_scoped_element(RegularLayout::FRAME_TAG_NAME, &registry);
    let attributes = {
        let name = name.clone();
        move || vec![("name", name.clone()), ("class", class.get())]
    };

    sync_attributes(&element, Dyn::new(attributes));
    let slots = html! {
        <slot name={name.clone()} />
        <slot name={format!("tab-{name}")} slot={"tab"} />
    };

    let _ = element.append_child(slots.node());
    foreign(&element)
}
