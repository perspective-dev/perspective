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

//! Three selects which each edit one field of a shared shape, with
//! their options from a `for` block.

use std::rc::Rc;

use perspective_ui::{Dyn, Root, Store, View, component, flush_sync, html, mount};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{Event, HtmlSelectElement, Node};

#[derive(Clone, PartialEq, Store)]
pub struct Shape {
    width: u32,
    height: u32,
    depth: u32,
    sizes: u32,
}

#[component]
fn Select(
    label: &'static str,
    selected: Dyn<u32>,
    sizes: Dyn<u32>,
    on_select: Rc<dyn Fn(u32)>,
) -> View {
    let on_change = move |event: Event| {
        let value = event
            .current_target()
            .map(|x| x.unchecked_into::<HtmlSelectElement>().value())
            .and_then(|x| x.parse().ok());

        if let Some(value) = value {
            on_select(value);
        }
    };

    html! {
        <label>
            {label}
            <select name={label} prop:value={ selected.get() } onchange={on_change}>
                for size in 1..=sizes.get() {
                    <option value={ size.to_string() }>{ size.to_string() }</option>
                }
            </select>
        </label>
    }
}

#[component]
fn ShapeEditor(shape: Store<Shape>) -> View {
    let on_width: Rc<dyn Fn(u32)> = Rc::new({
        let shape = shape.clone();
        move |x| shape.set_width(x)
    });

    let on_height: Rc<dyn Fn(u32)> = Rc::new({
        let shape = shape.clone();
        move |x| shape.set_height(x)
    });

    let on_depth: Rc<dyn Fn(u32)> = Rc::new({
        let shape = shape.clone();
        move |x| shape.set_depth(x)
    });

    let width = {
        let shape = shape.clone();
        move || shape.width()
    };

    let height = {
        let shape = shape.clone();
        move || shape.height()
    };

    let depth = {
        let shape = shape.clone();
        move || shape.depth()
    };

    let sizes = Dyn::new({
        let shape = shape.clone();
        move || shape.sizes()
    });

    html! {
        <div class="shape">
            <Select label="width" selected={width} sizes={sizes.clone()} on_select={on_width} />
            <Select label="height" selected={height} sizes={sizes.clone()} on_select={on_height} />
            <Select label="depth" selected={depth} sizes={sizes} on_select={on_depth} />
            <output>{ format!("{}x{}x{}", shape.width(), shape.height(), shape.depth()) }</output>
        </div>
    }
}

#[wasm_bindgen]
pub struct SelectFixture {
    shape: Store<Shape>,
    _root: Root,
}

#[wasm_bindgen]
impl SelectFixture {
    #[wasm_bindgen(constructor)]
    pub fn new(target: &Node) -> SelectFixture {
        Self::showing(target, 1, 1, 1)
    }

    pub fn showing(target: &Node, width: u32, height: u32, depth: u32) -> SelectFixture {
        let shape = Store::new(Shape {
            width,
            height,
            depth,
            sizes: 3,
        });

        let root = mount(target, {
            let shape = shape.clone();
            move || html! { <ShapeEditor shape={shape} /> }
        });

        SelectFixture { shape, _root: root }
    }

    pub fn set(&self, width: u32, height: u32, depth: u32) {
        self.shape.update(|x| Shape {
            width,
            height,
            depth,
            ..x.clone()
        });

        flush_sync();
    }

    pub fn resize(&self, sizes: u32, width: u32) {
        self.shape.update(|x| Shape {
            sizes,
            width,
            ..x.clone()
        });

        flush_sync();
    }

    pub fn shape(&self) -> Vec<u32> {
        let shape = self.shape.peek();
        vec![shape.width, shape.height, shape.depth]
    }
}
