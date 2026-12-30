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

//! F12: a queue of operations, one of which a later one covers before it
//! starts.

use std::cell::RefCell;
use std::rc::Rc;

use perspective_ui::Scope;
use perspective_ui::event::Event;
use perspective_ui::task::{Abort, Queue, QueueCx, QueueKind, Settled};
use wasm_bindgen::prelude::*;

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn record(entry: impl Into<String>) {
    LOG.with(|x| x.borrow_mut().push(entry.into()));
}

struct Write {
    keys: u32,
}

impl QueueKind for Write {
    type Error = String;

    fn covers(&self, earlier: &Self) -> bool {
        earlier.keys & !self.keys == 0
    }
}

#[wasm_bindgen]
pub struct QueueFixture {
    owner: Option<Scope>,
    watch: Scope,
    queue: Queue<Write>,
    gate: Rc<Event<bool>>,
}

impl Default for QueueFixture {
    fn default() -> Self {
        let owner = Scope::new();
        let queue = Queue::new(&owner);
        Self {
            owner: Some(owner),
            watch: Scope::new(),
            queue,
            gate: Rc::default(),
        }
    }
}

#[wasm_bindgen]
impl QueueFixture {
    #[wasm_bindgen(constructor)]
    pub fn new() -> QueueFixture {
        QueueFixture::default()
    }

    pub fn push(&self, name: String, keys: u32) {
        let gate = self.gate.clone();
        let label = name.clone();
        let step = move |cx: QueueCx<Write>| async move {
            record(format!("start:{label}"));
            let ok = gate.next().await.unwrap_or_default();
            let state = if cx.is_live() { "live" } else { "stale" };
            record(format!("end:{label}:{state}"));
            if ok {
                Ok(None)
            } else {
                Err(format!("failed:{label}"))
            }
        };

        let ticket = self.queue.push(Write { keys }, step);
        self.watch.spawn(
            Abort::Drop,
            move |_| ticket.settle(),
            move |settled| {
                let outcome = match settled {
                    Settled::Done => "done".to_owned(),
                    Settled::Failed(error) => error,
                    Settled::Cancelled => "cancelled".to_owned(),
                };

                record(format!("ticket:{name}:{outcome}"));
            },
        );
    }

    pub fn finish(&self, ok: bool) {
        self.gate.emit(ok);
    }

    pub fn watch_idle(&self) {
        let queue = self.queue.clone();
        self.watch.spawn(
            Abort::Drop,
            move |_| async move { queue.idle().await },
            |()| record("idle"),
        );
    }

    pub fn release(&mut self) {
        self.owner = None;
    }
}

#[wasm_bindgen]
pub fn queue_log() -> Vec<String> {
    LOG.with(|x| std::mem::take(&mut *x.borrow_mut()))
}
