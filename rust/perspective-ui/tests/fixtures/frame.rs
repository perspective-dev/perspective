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

//! A handler on an element which has a shadow root, for events in the
//! children it slots, one of which is a foreign element.

use std::cell::RefCell;

use perspective_ui::{Root, State, Store, Value, View, component, foreign, html, mount};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{Element, Event, EventTarget, Node};

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn id_of(target: Option<EventTarget>) -> String {
    target
        .and_then(|x| x.dyn_into::<Element>().ok())
        .map_or_else(String::new, |x| x.id())
}

fn record(name: &str, event: &Event) {
    let at = id_of(event.current_target());
    let from = id_of(event.target());
    LOG.with(|x| x.borrow_mut().push(format!("{name}:{at}:{from}")));
}

#[component]
fn Framed(plugin: Node, shown: State<bool>, title: State<String>) -> View {
    html! {
        <x-frame
            id="frame"
            title={ title.value() }
            onclick={|event| record("click", &event)}
            onpointerdown={|event| record("pointerdown", &event)}
        >
            <span id="own">"own"</span>
            if shown.value() {
                {..foreign(&plugin)}
            }
        </x-frame>
    }
}

#[wasm_bindgen]
pub struct FrameFixture {
    shown: State<bool>,
    title: State<String>,
    root: Option<Root>,
}

#[wasm_bindgen]
impl FrameFixture {
    #[wasm_bindgen(constructor)]
    pub fn new(target: &Node, plugin: &Node) -> FrameFixture {
        let shown = Store::new(Value(true));
        let title = Store::new(Value("first".to_owned()));
        let root = mount(target, {
            let plugin = plugin.clone();
            let shown = shown.clone();
            let title = title.clone();
            move || html! { <Framed {plugin} {shown} {title} /> }
        });

        FrameFixture {
            shown,
            title,
            root: Some(root),
        }
    }

    pub fn set_shown(&self, shown: bool) {
        self.shown.set(shown);
    }

    pub fn set_title(&self, title: String) {
        self.title.set(title);
    }

    pub fn unmount(&mut self) {
        self.root = None;
    }
}

#[wasm_bindgen]
pub fn frame_log() -> Vec<String> {
    LOG.with(|x| std::mem::take(&mut *x.borrow_mut()))
}
