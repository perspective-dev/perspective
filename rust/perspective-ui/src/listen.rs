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

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use web_sys::Event;

use crate::dom;
use crate::runtime::batch;

type Handler = Rc<dyn Fn(Event)>;

#[derive(Default)]
struct Table {
    handlers: Vec<Option<Handler>>,
    free: Vec<u32>,
    ready: bool,
}

thread_local! {
    static TABLE: RefCell<Table> = RefCell::default();
}

fn dispatch(id: u32, event: Event) {
    let handler = TABLE.with(|x| x.borrow().handlers.get(id as usize).cloned().flatten());
    if let Some(handler) = handler {
        batch(|| handler(event));
    }
}

fn register(handler: Handler) -> u32 {
    TABLE.with(|x| {
        let mut table = x.borrow_mut();
        if !table.ready {
            table.ready = true;
            let closure = Closure::<dyn Fn(u32, Event)>::new(dispatch);
            dom::set_dispatch(closure.as_ref());
            closure.forget();
        }

        match table.free.pop() {
            Some(id) => {
                table.handlers[id as usize] = Some(handler);
                id
            },
            None => {
                table.handlers.push(Some(handler));
                table.handlers.len() as u32 - 1
            },
        }
    })
}

/// How a listener is registered, as `addEventListener` takes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListenOptions {
    pub capture: bool,
    pub passive: Option<bool>,
    pub once: bool,
}

impl ListenOptions {
    pub(crate) fn flags(self) -> u32 {
        let passive = match self.passive {
            Some(true) => 2,
            Some(false) => 4,
            None => 0,
        };

        self.capture as u32 | passive | (self.once as u32) << 3
    }
}

/// The native listeners of one scope, which are removed together.
#[derive(Default)]
pub(crate) struct Listeners {
    ids: Vec<u32>,
}

impl Listeners {
    fn id(&mut self, handler: Handler) -> u32 {
        let id = register(handler);
        self.ids.push(id);
        id
    }

    /// Listen at the marked node `k` of `nodes`, for the event which is
    /// number `name` of the names of their template.
    pub(crate) fn add(&mut self, nodes: &JsValue, k: u32, name: u32, flags: u32, handler: Handler) {
        dom::listen(nodes, k, name, self.id(handler), flags);
    }

    pub(crate) fn add_on(&mut self, target: &JsValue, name: &str, flags: u32, handler: Handler) {
        dom::listen_on(target, name, self.id(handler), flags);
    }

    pub(crate) fn release(self) {
        for id in &self.ids {
            dom::unlisten(*id);
        }

        TABLE.with(|x| {
            let mut table = x.borrow_mut();
            for id in self.ids {
                table.handlers[id as usize] = None;
                table.free.push(id);
            }
        });
    }
}
