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

//! A `for` list of unique names which are reordered, and a `for` list
//! of positions with a text input in each.

use perspective_ui::{
    Root, Store, View, component, flush_sync, html_per_binding, html_selective, mount, row_index,
};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{HtmlInputElement, InputEvent, Node};

#[derive(Clone, Default, PartialEq, Store)]
pub struct Columns {
    names: Vec<String>,
    selected: Option<String>,
    pub(crate) filters: Vec<String>,
}

pub(crate) fn edited(columns: &Columns, i: usize, term: String) -> Columns {
    let mut filters = columns.filters.clone();
    if let Some(filter) = filters.get_mut(i) {
        *filter = term;
    }

    Columns {
        filters,
        ..columns.clone()
    }
}

pub(crate) fn removed(columns: &Columns, i: usize) -> Columns {
    let mut filters = columns.filters.clone();
    if i < filters.len() {
        filters.remove(i);
    }

    Columns {
        filters,
        ..columns.clone()
    }
}

macro_rules! lists {
    ($name:ident, $html:ident) => {
        #[component]
        fn $name(columns: Store<Columns>) -> View {
            $html! {
                <style>
                    ".name { transition: opacity 60s linear; }"
                    ".name.selected { opacity: 0.5; }"
                </style>
                <ul id="names">
                    for name in columns.names() {
                        <li
                            class="name"
                            class:selected={ columns.selected().as_ref() == Some(&name) }
                            data-index={ row_index() }
                        >
                            <span class="label">{ name.clone() }</span>
                            <input class="note" type="text" />
                        </li>
                    }
                </ul>
                <ul id="filters">
                    for i in 0..columns.filters().len() {
                        <li class="filter">
                            <input
                                class="term"
                                type="text"
                                prop:value={ columns.filters().get(i).cloned() }
                                oninput={
                                    let columns = columns.clone();
                                    move |event: InputEvent| {
                                        let target = event.target().unwrap();
                                        let term = target.unchecked_into::<HtmlInputElement>().value();
                                        columns.update(|x| edited(x, i, term));
                                    }
                                }
                            />
                            <button
                                class="remove"
                                onclick={
                                    let columns = columns.clone();
                                    move |_| columns.update(|x| removed(x, i))
                                }
                            >
                                "x"
                            </button>
                        </li>
                    }
                </ul>
            }
        }
    };
}

lists!(ListsPerBinding, html_per_binding);
lists!(ListsSelective, html_selective);

#[wasm_bindgen]
pub struct ListsFixture {
    columns: Store<Columns>,
    _root: Root,
}

#[wasm_bindgen]
impl ListsFixture {
    pub fn per_binding(target: &Node) -> ListsFixture {
        let columns = Store::<Columns>::default();
        let root = mount(target, {
            let columns = columns.clone();
            move || ListsPerBinding::builder().columns(columns).build()
        });

        ListsFixture {
            columns,
            _root: root,
        }
    }

    pub fn selective(target: &Node) -> ListsFixture {
        let columns = Store::<Columns>::default();
        let root = mount(target, {
            let columns = columns.clone();
            move || ListsSelective::builder().columns(columns).build()
        });

        ListsFixture {
            columns,
            _root: root,
        }
    }

    pub fn set_names(&self, names: Vec<String>) {
        self.columns.set_names(names);
    }

    pub fn set_selected(&self, name: Option<String>) {
        self.columns.set_selected(name);
    }

    pub fn set_filters(&self, filters: Vec<String>) {
        self.columns.set_filters(filters);
    }

    pub fn filters(&self) -> Vec<String> {
        self.columns.peek().filters.clone()
    }

    pub fn flush(&self) {
        flush_sync();
    }
}
