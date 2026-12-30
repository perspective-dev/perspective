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

//! A status bar whose per-tick field changes one text node.

use std::cell::Cell;
use std::rc::Rc;

use perspective_ui::{
    Root, Store, View, component, flush_sync, html_per_binding, html_selective, mount,
};
use wasm_bindgen::prelude::*;
use web_sys::Node;

#[derive(Clone, Copy, PartialEq)]
pub struct Stats {
    pub(crate) num_rows: u32,
}

#[derive(Clone, Default, PartialEq, Store)]
pub struct Session {
    title: Option<String>,
    stats: Option<Stats>,
    error: Option<String>,
}

#[derive(Clone, Default)]
struct Shared {
    session: Store<Session>,
    evaluations: Rc<Cell<u32>>,
    resets: Rc<Cell<u32>>,
}

macro_rules! status_bar {
    ($name:ident, $html:ident) => {
        #[component]
        fn $name(
            session: Store<Session>,
            evaluations: Rc<Cell<u32>>,
            resets: Rc<Cell<u32>>,
        ) -> View {
            let evaluated = move || evaluations.set(evaluations.get() + 1);
            $html! {
                <div class="status" class:errored={ evaluated(); session.error().is_some() }>
                    <span class="rows">{ evaluated(); session.stats().map(|x| x.num_rows) }</span>
                    <span class="title">{ evaluated(); session.title() }</span>
                    <button onclick={move |_| resets.set(resets.get() + 1)}>"Reset"</button>
                </div>
            }
        }
    };
}

status_bar!(StatusBarPerBinding, html_per_binding);
status_bar!(StatusBarSelective, html_selective);

#[wasm_bindgen]
pub struct StatusBarFixture {
    shared: Shared,
    _root: Root,
}

#[wasm_bindgen]
impl StatusBarFixture {
    pub fn per_binding(target: &Node) -> StatusBarFixture {
        let shared = Shared::default();
        let root = mount(target, {
            let shared = shared.clone();
            move || {
                StatusBarPerBinding::builder()
                    .session(shared.session)
                    .evaluations(shared.evaluations)
                    .resets(shared.resets)
                    .build()
            }
        });

        StatusBarFixture {
            shared,
            _root: root,
        }
    }

    pub fn selective(target: &Node) -> StatusBarFixture {
        let shared = Shared::default();
        let root = mount(target, {
            let shared = shared.clone();
            move || {
                StatusBarSelective::builder()
                    .session(shared.session)
                    .evaluations(shared.evaluations)
                    .resets(shared.resets)
                    .build()
            }
        });

        StatusBarFixture {
            shared,
            _root: root,
        }
    }

    pub fn tick(&self, num_rows: u32) {
        self.shared.session.set_stats(Some(Stats { num_rows }));
    }

    pub fn set_title(&self, title: Option<String>) {
        self.shared.session.set_title(title);
    }

    pub fn set_error(&self, error: Option<String>) {
        self.shared.session.set_error(error);
    }

    pub fn evaluations(&self) -> u32 {
        self.shared.evaluations.get()
    }

    pub fn resets(&self) -> u32 {
        self.shared.resets.get()
    }

    pub fn flush(&self) {
        flush_sync();
    }
}
