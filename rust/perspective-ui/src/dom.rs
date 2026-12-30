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

//! Bindings to `dom.js`, through which templates are copied, written and
//! placed.

use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/src/dom.js")]
extern "C" {
    pub(crate) fn set_dispatch(f: &JsValue);

    pub(crate) fn prepare(html: &str, count: u32, names: &str) -> JsValue;

    pub(crate) fn instantiate(prepared: &JsValue, registry: &JsValue) -> JsValue;

    pub(crate) fn write(nodes: &JsValue, k: u32, kind: u8, name: u32, value: &JsValue);

    #[wasm_bindgen(js_name = write)]
    pub(crate) fn write_num(nodes: &JsValue, k: u32, kind: u8, name: u32, value: f64);

    #[wasm_bindgen(js_name = write)]
    pub(crate) fn write_str(nodes: &JsValue, k: u32, kind: u8, name: u32, value: &str);

    pub(crate) fn insert(nodes: &JsValue, k: u32, child: &web_sys::Node);

    pub(crate) fn node(nodes: &JsValue, k: i32) -> web_sys::Node;

    pub(crate) fn fragment() -> web_sys::Node;

    pub(crate) fn place(view: &web_sys::Node, edges: u8, before: &JsValue) -> JsValue;

    #[wasm_bindgen(js_name = place)]
    pub(crate) fn place_in(
        view: &web_sys::Node,
        edges: u8,
        before: &JsValue,
        parent: &web_sys::Node,
    ) -> JsValue;

    pub(crate) fn clear(extent: &JsValue);

    pub(crate) fn move_before(extent: &JsValue, before: &JsValue);

    pub(crate) fn listen(nodes: &JsValue, k: u32, name: u32, id: u32, flags: u32);

    pub(crate) fn listen_on(target: &JsValue, name: &str, id: u32, flags: u32);

    pub(crate) fn unlisten(id: u32);

    pub(crate) fn registry_of(target: &web_sys::Node) -> JsValue;

    pub(crate) fn sheet(css: &str) -> JsValue;

    pub(crate) fn adopt(node: &web_sys::Node, sheet: &JsValue);

    pub(crate) fn portal(tag: &str, registry: &JsValue, sheet: &JsValue) -> web_sys::HtmlElement;
}
