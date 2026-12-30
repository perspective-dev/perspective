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

//! The forms `html!` and `#[component]` accept, in one template.

use std::cell::Cell;
use std::rc::Rc;

use perspective_ui::{BindValue, Dyn, NodeRef, Root, Store, View, component, html, mount};
use wasm_bindgen::prelude::*;
use web_sys::{Element, Event, MouseEvent, Node};

#[derive(Clone, Default, PartialEq, Store)]
pub struct Fields {
    text: String,
    href: Option<String>,
    hidden: bool,
    n: u32,
}

#[component]
fn Badge(text: &'static str, count: Option<u32>, note: Option<Dyn<String>>) -> View {
    let count = count.unwrap_or(1);
    let note = note.unwrap_or_default();

    html! {
        <span class="badge" data-count={count}>{text}": "{ note.get() }</span>
    }
}

fn default_prefix() -> String {
    "value".to_owned()
}

#[component]
fn Shown<T: Into<BindValue> + Clone + 'static>(value: T, prefix: Option<String>) -> View {
    let prefix = prefix.unwrap_or_else(default_prefix);

    html! {
        <span class="shown">{ prefix.clone() }"="{ value.clone() }</span>
    }
}

#[component]
fn Grammar(
    fields: Store<Fields>,
    input: NodeRef,
    clicks: Rc<Cell<u32>>,
    pings: Rc<Cell<u32>>,
) -> View {
    let on_click = move |_: MouseEvent| clicks.set(clicks.get() + 1);
    let on_ping = move |_: Event| pings.set(pings.get() + 1);
    let note = {
        let fields = fields.clone();
        move || fields.text()
    };

    html! {
        <>
            <p id="escaped" title="a \"quoted\" & <tag>">"1 < 2 & 3 > 2"</p>
            <input ref={input} id="field" type="text" disabled prop:value={ fields.text() } />
            <a id="link" href={ fields.href() } hidden={ fields.hidden() } data-n={ fields.n() }>
                "link"
            </a>
            <br />
            <style>".grammar > p { color: red; }"</style>
            <Badge text="plain" />
            <Badge text="full" count={3} note={note} />
            <button id="once" onclick:once={on_click} on:ping={on_ping}>"once"</button>
            <Shown value={7u32} />
            <Shown value="seven" prefix={ "name".to_owned() } />
        </>
    }
}

#[wasm_bindgen]
pub struct GrammarFixture {
    fields: Store<Fields>,
    input: NodeRef,
    clicks: Rc<Cell<u32>>,
    pings: Rc<Cell<u32>>,
    _root: Root,
}

#[wasm_bindgen]
impl GrammarFixture {
    #[wasm_bindgen(constructor)]
    pub fn new(target: &Node) -> GrammarFixture {
        let fields = Store::<Fields>::default();
        let input = NodeRef::default();
        let clicks = Rc::<Cell<u32>>::default();
        let pings = Rc::<Cell<u32>>::default();
        let root = mount(target, {
            let fields = fields.clone();
            let input = input.clone();
            let clicks = clicks.clone();
            let pings = pings.clone();
            move || html! { <Grammar {fields} {input} {clicks} {pings} /> }
        });

        GrammarFixture {
            fields,
            input,
            clicks,
            pings,
            _root: root,
        }
    }

    pub fn set(&self, text: String, href: Option<String>, hidden: bool, n: u32) {
        self.fields.swap(Fields {
            text,
            href,
            hidden,
            n,
        });
    }

    pub fn ref_id(&self) -> Option<String> {
        self.input.cast::<Element>().map(|x| x.id())
    }

    pub fn clicks(&self) -> u32 {
        self.clicks.get()
    }

    pub fn pings(&self) -> u32 {
        self.pings.get()
    }
}
