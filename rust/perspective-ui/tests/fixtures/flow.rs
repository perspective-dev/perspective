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

//! The block forms `html!` accepts, and the children of a component, in
//! one template.

use std::cell::Cell;
use std::rc::Rc;

use perspective_ui::{
    Children, Dyn, Root, RowIndex, Scope, Store, View, component, flush_sync, html, mount,
    row_index,
};
use wasm_bindgen::prelude::*;
use web_sys::Node;

#[derive(Clone, Default, PartialEq)]
pub enum Tab {
    #[default]
    Style,
    Attributes,
    Debug(u32),
}

#[derive(Clone, Default, PartialEq, Store)]
pub struct Flow {
    selected: Option<String>,
    tab: Tab,
    level: u32,
    items: Vec<String>,
    open: bool,
    title: String,
}

#[component]
fn Frame(title: Dyn<String>, children: Option<Children>) -> View {
    let children = children.unwrap_or_default();

    html! {
        <fieldset class="frame">
            <legend>{ title.get() }</legend>
            {..children}
        </fieldset>
    }
}

#[component]
fn Toggle(open: Dyn<bool>, children: Children) -> View {
    html! {
        <div class="toggle">
            if open.get() {
                {..&children}
            }
        </div>
    }
}

#[component]
fn Chip(name: String, dropped: Rc<Cell<u32>>) -> View {
    Scope::current().on_cleanup(move || dropped.set(dropped.get() + 1));
    html! {
        <b class="chip">{ name.clone() }</b>
    }
}

#[component]
fn FlowDemo(flow: Store<Flow>, dropped: Rc<Cell<u32>>, picked: Rc<Cell<usize>>) -> View {
    html! {
        <div id="selected">
            if let Some(name) = flow.selected() {
                <em>{ name }</em>
            } else {
                "nothing"
            }
        </div>
        <div id="tab">
            match flow.tab() {
                Tab::Style => {
                    <i>"style"</i>
                }
                Tab::Debug(n) if n > flow.level() => {
                    <i>"debug "{ n }</i>
                }
                Tab::Attributes | Tab::Debug(_) => {
                    <i>"other"</i>
                }
            }
        </div>
        <div id="chain">
            if flow.level() == 0 {
                "zero"
            } else if flow.level() == 1 {
                "one"
            } else {
                "many"
            }
        </div>
        <Frame title={
            let flow = flow.clone();
            move || flow.title()
        }>
            <span id="inside">{ flow.title() }</span>
            if flow.open() {
                for item in flow.items() {
                    <Chip name={ item } dropped={ dropped.clone() } />
                }
            }
        </Frame>
        <Frame title={ || "empty".to_owned() } />
        <Toggle open={
            let flow = flow.clone();
            move || flow.open()
        }>
            <u id="toggled">{ flow.title() }</u>
        </Toggle>
        <ol id="pairs">
            for item in flow.items() {
                <li class="term">{ item.clone() }</li>
                <li
                    class="index"
                    onclick={
                        let row = RowIndex::current();
                        let picked = picked.clone();
                        move |_| picked.set(row.get())
                    }
                >
                    { row_index() }
                    if flow.selected().as_ref() == Some(&item) {
                        "*"
                    }
                </li>
            }
        </ol>
        <p id="plain">
            for item in flow.items() {
                { item }
                ", "
            }
        </p>
    }
}

#[wasm_bindgen]
pub struct FlowFixture {
    flow: Store<Flow>,
    dropped: Rc<Cell<u32>>,
    picked: Rc<Cell<usize>>,
    root: Option<Root>,
}

#[wasm_bindgen]
impl FlowFixture {
    #[wasm_bindgen(constructor)]
    pub fn new(target: &Node) -> FlowFixture {
        let flow = Store::<Flow>::default();
        let dropped = Rc::<Cell<u32>>::default();
        let picked = Rc::new(Cell::new(usize::MAX));
        let root = mount(target, {
            let flow = flow.clone();
            let dropped = dropped.clone();
            let picked = picked.clone();
            move || html! { <FlowDemo {flow} {dropped} {picked} /> }
        });

        FlowFixture {
            flow,
            dropped,
            picked,
            root: Some(root),
        }
    }

    pub fn unmount(&mut self) {
        self.root = None;
    }

    pub fn set_selected(&self, selected: Option<String>) {
        self.flow.set_selected(selected);
    }

    pub fn set_tab(&self, tab: &str, n: u32) {
        self.flow.set_tab(match tab {
            "style" => Tab::Style,
            "attributes" => Tab::Attributes,
            _ => Tab::Debug(n),
        });
    }

    pub fn set_level(&self, level: u32) {
        self.flow.set_level(level);
    }

    pub fn set_items(&self, items: Vec<String>) {
        self.flow.set_items(items);
    }

    pub fn set_open(&self, open: bool) {
        self.flow.set_open(open);
    }

    pub fn set_title(&self, title: String) {
        self.flow.set_title(title);
    }

    pub fn dropped(&self) -> u32 {
        self.dropped.get()
    }

    pub fn picked(&self) -> Option<usize> {
        Some(self.picked.get()).filter(|x| *x != usize::MAX)
    }

    pub fn flush(&self) {
        flush_sync();
    }
}
