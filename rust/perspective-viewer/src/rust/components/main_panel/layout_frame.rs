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

use wasm_bindgen::JsValue;
use web_sys::Element;
use yew::prelude::*;

use crate::js::RegularLayout;
use crate::ui::HostElement;
use crate::utils::{create_scoped_element, internal_registry};

#[derive(Properties, PartialEq)]
pub struct LayoutFrameProps {
    /// The panel id this frame is placed under.
    pub name: String,

    #[prop_or_default]
    pub class: Classes,
}

/// One `<regular-layout-frame>` cell, forwarding the panel's plugin and tab
/// slots.
pub struct LayoutFrame {
    element: Element,
}

impl Component for LayoutFrame {
    type Message = ();
    type Properties = LayoutFrameProps;

    fn create(_ctx: &Context<Self>) -> Self {
        let registry: JsValue = internal_registry();
        Self {
            element: create_scoped_element(RegularLayout::FRAME_TAG_NAME, &registry),
        }
    }

    fn view(&self, ctx: &Context<Self>) -> Html {
        let name = ctx.props().name.clone();
        let attributes = vec![
            ("name", name.clone()),
            ("class", ctx.props().class.to_string()),
        ];
        html! {
            <HostElement element={self.element.clone()} {attributes}>
                <slot name={name.clone()} />
                <slot name={format!("tab-{name}")} slot="tab" />
            </HostElement>
        }
    }
}
