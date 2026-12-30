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
//! A template with more bindings than its one observer tells apart.

use std::cell::RefCell;
use std::rc::Rc;

use perspective_ui::{Root, Store, View, component, flush_sync, html_selective, mount};
use wasm_bindgen::prelude::*;
use web_sys::Node;

#[derive(Clone, Default, PartialEq, Store)]
pub struct Wide {
    first: u32,
    near: u32,
    late: u32,
    later: u32,
}

macro_rules! wide {
    ($($filler:tt)*) => {
        #[component]
        fn WideRow(wide: Store<Wide>, ran: Rc<RefCell<Vec<u32>>>) -> View {
            let ran = move |position: u32| ran.borrow_mut().push(position);
            html_selective! {
                <p id="wide">
                    <i>{ ran(0); wide.first() }</i>
                    $( <b>{ $filler }</b> )*
                    <i>{ ran(62); wide.near() }</i>
                    <i>{ ran(63); wide.late() }</i>
                    <i>{ ran(64); wide.later() }</i>
                </p>
            }
        }
    };
}

wide!(1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61);

#[wasm_bindgen]
pub struct WideFixture {
    wide: Store<Wide>,
    ran: Rc<RefCell<Vec<u32>>>,
    _root: Root,
}

#[wasm_bindgen]
impl WideFixture {
    #[wasm_bindgen(constructor)]
    pub fn new(target: &Node) -> WideFixture {
        let wide = Store::<Wide>::default();
        let ran = Rc::<RefCell<Vec<u32>>>::default();
        let root = mount(target, {
            let wide = wide.clone();
            let ran = ran.clone();
            move || WideRow::builder().wide(wide).ran(ran).build()
        });

        WideFixture {
            wide,
            ran,
            _root: root,
        }
    }

    pub fn set(&self, first: u32, near: u32, late: u32, later: u32) {
        self.wide.swap(Wide {
            first,
            near,
            late,
            later,
        });
    }

    pub fn ran(&self) -> Vec<u32> {
        std::mem::take(&mut *self.ran.borrow_mut())
    }

    pub fn flush(&self) {
        flush_sync();
    }
}
