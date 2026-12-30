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

//! F13: a burst of callers on a lock which lets them share a run.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use perspective_ui::Scope;
use perspective_ui::event::Event;
use perspective_ui::task::{Abort, Latest, Locked};
use wasm_bindgen::prelude::*;

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn record(entry: impl Into<String>) {
    LOG.with(|x| x.borrow_mut().push(entry.into()));
}

#[wasm_bindgen]
#[derive(Default)]
pub struct LatestFixture {
    scope: Scope,
    latest: Latest,
    gate: Rc<Event<bool>>,
    running: Rc<Cell<u32>>,
    most: Rc<Cell<u32>>,
}

#[wasm_bindgen]
impl LatestFixture {
    #[wasm_bindgen(constructor)]
    pub fn new() -> LatestFixture {
        LatestFixture::default()
    }

    pub fn call(&self, name: String) {
        let (latest, gate) = (self.latest.clone(), self.gate.clone());
        let (running, most) = (self.running.clone(), self.most.clone());
        let label = name.clone();
        let section = move |_: Locked| async move {
            running.set(running.get() + 1);
            most.set(most.get().max(running.get()));
            record(format!("start:{label}"));
            let ok = gate.next().await.unwrap_or_default();
            running.set(running.get() - 1);
            if ok {
                Ok(1_u32)
            } else {
                Err(format!("failed:{label}"))
            }
        };

        self.scope.spawn(
            Abort::Drop,
            move |_| async move { latest.run(section).await },
            move |out: Result<u32, String>| {
                let outcome = out.map_or_else(|error| error, |runs| runs.to_string());
                record(format!("settled:{name}:{outcome}"));
            },
        );
    }

    pub fn finish(&self, ok: bool) {
        self.gate.emit(ok);
    }

    pub fn most(&self) -> u32 {
        self.most.get()
    }

    pub fn is_held(&self) -> bool {
        self.latest.is_held()
    }
}

#[wasm_bindgen]
pub fn latest_log() -> Vec<String> {
    LOG.with(|x| std::mem::take(&mut *x.borrow_mut()))
}
