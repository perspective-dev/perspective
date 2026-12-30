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

//! F16: a template which the browser's parser re-arranges.

use perspective_ui::{Root, State, Store, Value, html, mount};
use wasm_bindgen::prelude::*;
use web_sys::Node;

#[wasm_bindgen]
pub struct TableFixture {
    rows: State<u32>,
    title: State<String>,
    _root: Root,
}

#[wasm_bindgen]
impl TableFixture {
    #[wasm_bindgen(constructor)]
    pub fn new(target: &Node) -> TableFixture {
        let rows = Store::new(Value(0));
        let title = Store::new(Value(String::new()));
        let root = mount(target, {
            let rows = rows.clone();
            let title = title.clone();
            move || {
                html! {
                    <table>
                        <tr>
                            <td>"Rows"</td>
                            <td class="rows">{ rows.value() }</td>
                        </tr>
                        <tr>
                            <td>"Title"</td>
                            <td class="title" class:long={ title.value().len() > 4 }>
                                { title.value() }
                            </td>
                        </tr>
                    </table>
                }
            }
        });

        TableFixture {
            rows,
            title,
            _root: root,
        }
    }

    pub fn set(&self, rows: u32, title: String) {
        self.rows.set(rows);
        self.title.set(title);
    }
}
