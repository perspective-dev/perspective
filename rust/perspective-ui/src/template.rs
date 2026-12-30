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
use std::sync::atomic::{AtomicU32, Ordering};

use wasm_bindgen::{JsCast, JsValue};
use web_sys::Event;

use crate::bind::{self, Part};
use crate::flow::{self, Context};
use crate::view::{NodeRef, View};
use crate::{dom, scope};

thread_local! {
    static MADE: RefCell<Vec<Rc<JsValue>>> = const { RefCell::new(Vec::new()) };
}

/// The object `make` gives, which is made on the first call for `slot` and
/// kept for the life of the page.
pub(crate) fn once(slot: &AtomicU32, make: &dyn Fn() -> JsValue) -> Rc<JsValue> {
    let at = slot.load(Ordering::Relaxed) as usize;
    if at > 0 {
        return MADE.with(|x| x.borrow()[at - 1].clone());
    }

    let made = Rc::new(make());
    MADE.with(|x| {
        let mut all = x.borrow_mut();
        all.push(made.clone());
        slot.store(all.len() as u32, Ordering::Relaxed);
    });

    made
}

/// The static HTML of one `html!` and the names its positions use, with a
/// space between them, both read by the browser on first use.
#[doc(hidden)]
pub struct Template {
    html: &'static str,
    marks: u32,
    edges: u8,
    names: &'static str,
    slot: AtomicU32,
}

impl Template {
    pub const fn new(html: &'static str, marks: u32, edges: u8, names: &'static str) -> Self {
        Self {
            html,
            marks,
            edges,
            names,
            slot: AtomicU32::new(0),
        }
    }

    fn prepared(&self) -> Rc<JsValue> {
        once(&self.slot, &|| {
            dom::prepare(self.html, self.marks, self.names)
        })
    }

    /// A copy of this template, made in the element registry of the root
    /// the current scope is mounted under.
    pub fn instantiate(&self) -> Instance {
        let none = JsValue::UNDEFINED;
        let registry = scope::current().registry();
        let registry = registry.as_deref().unwrap_or(&none);
        Instance(
            Rc::new(dom::instantiate(&self.prepared(), registry)),
            self.edges,
        )
    }
}

/// One copy of a template, with its marked nodes by number.
#[doc(hidden)]
pub struct Instance(Rc<JsValue>, u8);

impl Instance {
    /// Bind `parts` to the values `context` computes, with one observer for
    /// each part if `each`, and one for all of them if not.
    pub fn bind(&self, parts: &'static [Part], each: bool, context: &Rc<Context>) {
        let scope = scope::current();
        if each {
            for i in 0..parts.len() {
                bind::group(&scope, self.0.clone(), &parts[i..=i], i, context.clone());
            }
        } else {
            bind::group(&scope, self.0.clone(), parts, 0, context.clone());
        }
    }

    /// Keep the content of an `if` or `match` block before the marked
    /// position `k`.
    pub fn when(&self, k: u32, slot: usize, context: &Rc<Context>) {
        flow::when(&self.0, k, slot, context);
    }

    /// Keep the rows of a `for` block before the marked position `k`.
    pub fn each(&self, k: u32, slot: usize, context: &Rc<Context>) {
        flow::each(&self.0, k, slot, context);
    }

    /// Call `handler` for the event which is number `name` of the
    /// template's names, at the marked node `k`.
    pub fn listen<E, F>(&self, k: u32, name: u32, flags: u32, handler: F)
    where
        E: JsCast + 'static,
        F: Fn(E) + 'static,
    {
        scope::current().listen(
            &self.0,
            k,
            name,
            flags,
            Rc::new(move |event: Event| handler(event.unchecked_into())),
        );
    }

    pub fn set_ref(&self, k: u32, node_ref: &NodeRef) {
        node_ref.set(Some(dom::node(&self.0, k as i32)));
        let node_ref = node_ref.clone();
        scope::current().on_cleanup(Box::new(move || node_ref.set(None)));
    }

    /// Put `view` where the marked position `k` is.
    pub fn insert(&self, k: u32, view: View) {
        dom::insert(&self.0, k, &view.node);
    }

    pub fn view(self) -> View {
        View {
            node: dom::node(&self.0, -1),
            edges: self.1,
        }
    }
}
