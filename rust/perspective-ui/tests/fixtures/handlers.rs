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

//! Native listeners on elements inside a shadow root.

use std::cell::RefCell;

use perspective_ui::{ListenOptions, Root, Scope, View, component, html, mount};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{Element, Event, MouseEvent, Node};

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn record(name: &str, event: &Event) {
    let id = event
        .current_target()
        .and_then(|x| x.dyn_into::<Element>().ok())
        .map_or_else(|| "root".to_owned(), |x| x.id());

    LOG.with(|x| x.borrow_mut().push(format!("{name}:{id}")));
}

#[component]
fn Handlers(target: Node) -> View {
    Scope::current().listen_on(
        &target,
        "click",
        ListenOptions::default(),
        |event: MouseEvent| record("click-target", &event),
    );

    html! {
        <div
            id="outer"
            onmouseenter={|event| record("mouseenter", &event)}
            onmouseleave={|event| record("mouseleave", &event)}
            onclick:capture={|event| record("click-capture", &event)}
        >
            <button id="inner" onclick={|event| record("click", &event)}>"Inner"</button>
        </div>
        <span
            id="handle"
            onpointerdown={|event| {
                let captured = event
                    .current_target()
                    .and_then(|x| x.dyn_into::<Element>().ok())
                    .is_some_and(|x| x.set_pointer_capture(event.pointer_id()).is_ok());

                record(if captured { "pointerdown-captured" } else { "pointerdown" }, &event);
            }}
        >
            "Handle"
        </span>
    }
}

#[wasm_bindgen]
pub struct HandlersFixture {
    _root: Root,
}

#[wasm_bindgen]
impl HandlersFixture {
    #[wasm_bindgen(constructor)]
    pub fn new(target: &Node) -> HandlersFixture {
        let root = mount(target, {
            let target = target.clone();
            move || html! { <Handlers target={target} /> }
        });

        HandlersFixture { _root: root }
    }
}

#[wasm_bindgen]
pub fn handlers_log() -> Vec<String> {
    LOG.with(|x| std::mem::take(&mut *x.borrow_mut()))
}
