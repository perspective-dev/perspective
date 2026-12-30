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

//! F11: the tasks of a scope which is released while they are in flight.

use std::cell::RefCell;
use std::rc::Rc;

use perspective_ui::event::Event;
use perspective_ui::task::{Abort, TaskCx};
use perspective_ui::{Root, Scope, State, Store, Value, View, component, html, mount};
use wasm_bindgen::prelude::*;
use web_sys::Node;

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn record(entry: impl Into<String>) {
    LOG.with(|x| x.borrow_mut().push(entry.into()));
}

struct Request(&'static str);

impl Drop for Request {
    fn drop(&mut self) {
        record(format!("dropped:{}", self.0));
    }
}

#[derive(Clone, Default, PartialEq, Store)]
pub struct Loaded {
    fast: String,
    safe: String,
}

#[component]
fn Loader(reply: Rc<Event<u32>>, loaded: Store<Loaded>) -> View {
    let scope = Scope::current();
    scope.effect({
        let loaded = loaded.clone();
        move || record(format!("shown:{}:{}", loaded.fast(), loaded.safe()))
    });

    scope.spawn(
        Abort::Drop,
        {
            let reply = reply.clone();
            move |_| async move {
                let _request = Request("read");
                reply.next().await.unwrap_or_default()
            }
        },
        {
            let loaded = loaded.clone();
            move |value: u32| {
                record("done:read");
                loaded.set_fast(value.to_string());
            }
        },
    );

    scope.spawn(
        Abort::AtCheckpoint,
        move |cx: TaskCx| async move {
            record("made:view");
            let value = reply.next().await.unwrap_or_default();
            if !cx.is_live() {
                record("deleted:view");
            }

            value
        },
        {
            let loaded = loaded.clone();
            move |value: u32| {
                record("done:write");
                loaded.set_safe(value.to_string());
            }
        },
    );

    html! {
        <span id="fast">{ loaded.fast() }</span>
        <span id="safe">{ loaded.safe() }</span>
    }
}

#[wasm_bindgen]
pub struct TasksFixture {
    reply: Rc<Event<u32>>,
    shown: State<bool>,
    _root: Root,
}

#[wasm_bindgen]
impl TasksFixture {
    #[wasm_bindgen(constructor)]
    pub fn new(target: &Node) -> TasksFixture {
        let reply = Rc::<Event<u32>>::default();
        let shown = Store::new(Value(true));
        let loaded = Store::<Loaded>::default();
        let root = mount(target, {
            let reply = reply.clone();
            let shown = shown.clone();
            move || {
                html! {
                    if shown.value() {
                        <Loader reply={ reply.clone() } loaded={ loaded.clone() } />
                    }
                }
            }
        });

        TasksFixture {
            reply,
            shown,
            _root: root,
        }
    }

    pub fn set_shown(&self, shown: bool) {
        self.shown.set(shown);
    }

    pub fn reply(&self, value: u32) {
        self.reply.emit(value);
    }
}

#[wasm_bindgen]
pub fn tasks_log() -> Vec<String> {
    LOG.with(|x| std::mem::take(&mut *x.borrow_mut()))
}
