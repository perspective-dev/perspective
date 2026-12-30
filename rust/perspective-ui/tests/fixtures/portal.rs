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

//! F10: a portal whose content listens on the document and on the
//! portal's host.

use std::cell::Cell;
use std::rc::Rc;

use perspective_ui::{
    ListenOptions, NodeRef, Portal, Root, Scope, Sheet, Store, View, component, html, mount,
};
use wasm_bindgen::prelude::*;
use web_sys::{Element, FocusEvent, KeyboardEvent, Node, PointerEvent};

static MENU: Sheet = Sheet::new(".menu { color: rgb(0, 0, 255); }");

#[derive(Clone, Default, PartialEq, Store)]
pub struct Menu {
    open: bool,
    label: String,
}

#[derive(Default)]
struct Counts {
    pointerdowns: Cell<u32>,
    blurs: Cell<u32>,
    closed: Cell<u32>,
}

fn add(count: &Cell<u32>) {
    count.set(count.get() + 1);
}

#[component]
fn MenuBody(host: NodeRef, menu: Store<Menu>, counts: Rc<Counts>) -> View {
    let scope = Scope::current();
    if let Some(host) = host.cast::<Element>() {
        host.set_id("menu");
        scope.listen_on(&host, "blur", ListenOptions::default(), {
            let counts = counts.clone();
            move |_: FocusEvent| add(&counts.blurs)
        });

        if let Some(document) = host.owner_document() {
            let capture = ListenOptions {
                capture: true,
                ..ListenOptions::default()
            };

            scope.listen_on(&document, "pointerdown", capture, {
                let counts = counts.clone();
                move |_: PointerEvent| add(&counts.pointerdowns)
            });

            scope.listen_on(&document, "keydown", capture, {
                let menu = menu.clone();
                move |event: KeyboardEvent| {
                    if event.key() == "Escape" {
                        menu.set_open(false);
                    }
                }
            });
        }
    }

    scope.on_cleanup(move || add(&counts.closed));
    html! {
        <div class="menu">
            <span class="label">{ menu.label() }</span>
            <button
                class="close"
                onclick={
                    let menu = menu.clone();
                    move |_| menu.set_open(false)
                }
            >
                "Close"
            </button>
        </div>
    }
}

#[component]
fn PortalDemo(menu: Store<Menu>, layer: Node, counts: Rc<Counts>) -> View {
    let host = NodeRef::default();
    html! {
        <button
            id="open"
            onclick={
                let menu = menu.clone();
                move |_| menu.set_open(true)
            }
        >
            "Open"
        </button>
        if menu.open() {
            <Portal mount={ layer.clone() } sheet={ &MENU } tag="x-menu" host={ host.clone() }>
                <MenuBody host={ host.clone() } menu={ menu.clone() } counts={ counts.clone() } />
            </Portal>
        }
        <p id="after">"after"</p>
    }
}

#[wasm_bindgen]
pub struct PortalFixture {
    menu: Store<Menu>,
    counts: Rc<Counts>,
    root: Option<Root>,
}

#[wasm_bindgen]
impl PortalFixture {
    #[wasm_bindgen(constructor)]
    pub fn new(target: &Node, layer: &Node) -> PortalFixture {
        let menu = Store::<Menu>::default();
        let counts = Rc::<Counts>::default();
        let root = mount(target, {
            let menu = menu.clone();
            let layer = layer.clone();
            let counts = counts.clone();
            move || html! { <PortalDemo {menu} {layer} {counts} /> }
        });

        PortalFixture {
            menu,
            counts,
            root: Some(root),
        }
    }

    pub fn set_open(&self, open: bool) {
        self.menu.set_open(open);
    }

    pub fn set_label(&self, label: String) {
        self.menu.set_label(label);
    }

    pub fn counts(&self) -> Vec<u32> {
        let Counts {
            pointerdowns,
            blurs,
            closed,
        } = &*self.counts;

        vec![pointerdowns.get(), blurs.get(), closed.get()]
    }

    pub fn unmount(&mut self) {
        self.root = None;
    }
}
