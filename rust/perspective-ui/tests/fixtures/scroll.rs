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

//! F18: a list which draws only the rows in view, modelled on
//! `ui/containers/scroll_panel.rs`: the parent is given the items, their
//! heights and a function which builds a row.

use std::rc::Rc;

use perspective_ui::{Dyn, Root, State, Store, Value, View, component, flush_sync, html, mount};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{Element, Event, Node};

const VIEWPORT: u32 = 100;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Item {
    name: Rc<str>,
    height: u32,
}

#[derive(Clone, Default, PartialEq)]
struct Window {
    before: u32,
    after: u32,
    items: Vec<Item>,
}

fn window(items: &[Item], top: u32) -> Window {
    let mut out = Window::default();
    let mut start = 0;
    for item in items {
        let end = start + item.height;
        if end <= top {
            out.before += item.height;
        } else if start >= top + VIEWPORT {
            out.after += item.height;
        } else {
            out.items.push(item.clone());
        }

        start = end;
    }

    out
}

#[component]
fn ScrollList(items: Dyn<Rc<[Item]>>, row: Rc<dyn Fn(Item) -> View>) -> View {
    let top = perspective_ui::Scope::current().state(0u32);
    let shown = perspective_ui::Scope::current().memo({
        let top = top.clone();
        move || Rc::new(window(&items.get(), top.value()))
    });

    let on_scroll = {
        move |event: Event| {
            if let Some(target) = event.current_target() {
                top.set(target.unchecked_into::<Element>().scroll_top().max(0.0) as u32);
            }
        }
    };

    let before = {
        let shown = shown.clone();
        move || format!("height:{}px", shown.get().before)
    };

    let after = {
        let shown = shown.clone();
        move || format!("height:{}px", shown.get().after)
    };

    html! {
        <div id="viewport" style="height:100px;overflow:auto" onscroll={on_scroll}>
            <div style={ before() }></div>
            for item in shown.get().items.clone() {
                {..row(item)}
            }
            <div style={ after() }></div>
        </div>
    }
}

fn items(count: u32) -> Rc<[Item]> {
    (0..count)
        .map(|i| Item {
            name: format!("row{i}").into(),
            height: if i % 2 == 0 { 20 } else { 30 },
        })
        .collect()
}

#[wasm_bindgen]
pub struct ScrollFixture {
    items: State<Rc<[Item]>>,
    _root: Root,
}

#[wasm_bindgen]
impl ScrollFixture {
    #[wasm_bindgen(constructor)]
    pub fn new(target: &Node) -> ScrollFixture {
        let list = Store::new(Value(items(1000)));
        let root = mount(target, {
            let list = list.clone();
            move || {
                let row: Rc<dyn Fn(Item) -> View> = Rc::new(|item: Item| {
                    html! {
                        <div class="row" style={ format!("height:{}px", item.height) }>
                            <input id={ item.name.clone() } type="text" />
                        </div>
                    }
                });

                html! { <ScrollList items={ move || list.value() } {row} /> }
            }
        });

        ScrollFixture {
            items: list,
            _root: root,
        }
    }

    pub fn resize(&self, count: u32) {
        self.items.set(items(count));
        flush_sync();
    }
}
