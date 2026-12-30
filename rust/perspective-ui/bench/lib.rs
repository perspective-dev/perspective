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

//! The `perspective-ui` entry for `js-framework-benchmark`: a table of rows
//! which are created, relabelled, selected, swapped and removed.

use std::cell::Cell;
use std::hash::{Hash, Hasher};

use perspective_ui::{Store, Value, View, component, html, mount};
use wasm_bindgen::prelude::*;
use web_sys::Node;

static ADJECTIVES: &[&str] = &[
    "pretty",
    "large",
    "big",
    "small",
    "tall",
    "short",
    "long",
    "handsome",
    "plain",
    "quaint",
    "clean",
    "elegant",
    "easy",
    "angry",
    "crazy",
    "helpful",
    "mushy",
    "odd",
    "unsightly",
    "adorable",
    "important",
    "inexpensive",
    "cheap",
    "expensive",
    "fancy",
];

static COLOURS: &[&str] = &[
    "red", "yellow", "blue", "green", "pink", "brown", "purple", "brown", "white", "black",
    "orange",
];

static NOUNS: &[&str] = &[
    "table", "chair", "house", "bbq", "desk", "car", "pony", "cookie", "sandwich", "burger",
    "pizza", "mouse", "keyboard",
];

thread_local! {
    static NEXT_ID: Cell<usize> = const { Cell::new(1) };
    static SEED: Cell<u32> = const { Cell::new(0x9e37_79b9) };
}

fn pick(words: &[&'static str]) -> &'static str {
    SEED.with(|seed| {
        let mut x = seed.get();
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        seed.set(x);
        words[x as usize % words.len()]
    })
}

/// One row, which is the same row for as long as it has the same `id`.
#[derive(Clone)]
struct Row {
    id: usize,
    label: Store<Value<String>>,
}

impl PartialEq for Row {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Row {}

impl Hash for Row {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

#[derive(Clone, Default, PartialEq, Store)]
struct Table {
    rows: Vec<Row>,
    selected: Option<usize>,
}

fn build(count: usize) -> Vec<Row> {
    let first = NEXT_ID.with(|next| next.replace(next.get() + count));
    (first..first + count)
        .map(|id| Row {
            id,
            label: Store::new(Value(format!(
                "{} {} {}",
                pick(ADJECTIVES),
                pick(COLOURS),
                pick(NOUNS)
            ))),
        })
        .collect()
}

fn run(table: &Store<Table>, count: usize) {
    table.swap(Table {
        rows: build(count),
        selected: None,
    });
}

fn add(table: &Store<Table>) {
    let mut rows = table.peek().rows.clone();
    rows.extend(build(1000));
    table.set_rows(rows);
}

fn update(table: &Store<Table>) {
    for row in table.peek().rows.iter().step_by(10) {
        row.label.set(format!("{} !!!", row.label.peek().0));
    }
}

fn swap_rows(table: &Store<Table>) {
    let mut rows = table.peek().rows.clone();
    if rows.len() > 998 {
        rows.swap(1, 998);
        table.set_rows(rows);
    }
}

fn remove(table: &Store<Table>, id: usize) {
    let mut rows = table.peek().rows.clone();
    rows.retain(|x| x.id != id);
    table.set_rows(rows);
}

#[component]
fn App(table: Store<Table>) -> View {
    html! {
        <div class="container">
            <div class="jumbotron">
                <div class="row">
                    <div class="col-md-6">
                        <h1>"perspective-ui"</h1>
                    </div>
                    <div class="col-md-6">
                        <div class="row">
                            <div class="col-sm-6 smallpad">
                                <button
                                    type="button"
                                    class="btn btn-primary btn-block"
                                    id="run"
                                    onclick={
                                        let table = table.clone();
                                        move |_| run(&table, 1000)
                                    }
                                >
                                    "Create 1,000 rows"
                                </button>
                            </div>
                            <div class="col-sm-6 smallpad">
                                <button
                                    type="button"
                                    class="btn btn-primary btn-block"
                                    id="runlots"
                                    onclick={
                                        let table = table.clone();
                                        move |_| run(&table, 10000)
                                    }
                                >
                                    "Create 10,000 rows"
                                </button>
                            </div>
                            <div class="col-sm-6 smallpad">
                                <button
                                    type="button"
                                    class="btn btn-primary btn-block"
                                    id="add"
                                    onclick={
                                        let table = table.clone();
                                        move |_| add(&table)
                                    }
                                >
                                    "Append 1,000 rows"
                                </button>
                            </div>
                            <div class="col-sm-6 smallpad">
                                <button
                                    type="button"
                                    class="btn btn-primary btn-block"
                                    id="update"
                                    onclick={
                                        let table = table.clone();
                                        move |_| update(&table)
                                    }
                                >
                                    "Update every 10th row"
                                </button>
                            </div>
                            <div class="col-sm-6 smallpad">
                                <button
                                    type="button"
                                    class="btn btn-primary btn-block"
                                    id="clear"
                                    onclick={
                                        let table = table.clone();
                                        move |_| table.swap(Table::default())
                                    }
                                >
                                    "Clear"
                                </button>
                            </div>
                            <div class="col-sm-6 smallpad">
                                <button
                                    type="button"
                                    class="btn btn-primary btn-block"
                                    id="swaprows"
                                    onclick={
                                        let table = table.clone();
                                        move |_| swap_rows(&table)
                                    }
                                >
                                    "Swap Rows"
                                </button>
                            </div>
                        </div>
                    </div>
                </div>
            </div>
            <table class="table table-hover table-striped test-data">
                <tbody id="tbody">
                    for row in table.rows() {
                        <tr class:danger={ table.selected() == Some(row.id) }>
                            <td class="col-md-1">{ row.id }</td>
                            <td class="col-md-4">
                                <a
                                    onclick={
                                        let table = table.clone();
                                        let id = row.id;
                                        move |_| table.set_selected(Some(id))
                                    }
                                >
                                    { row.label.value() }
                                </a>
                            </td>
                            <td class="col-md-1">
                                <a
                                    onclick={
                                        let table = table.clone();
                                        let id = row.id;
                                        move |_| remove(&table, id)
                                    }
                                >
                                    <span class="glyphicon glyphicon-remove" aria-hidden="true"></span>
                                </a>
                            </td>
                            <td class="col-md-6"></td>
                        </tr>
                    }
                </tbody>
            </table>
            <span class="preloadicon glyphicon glyphicon-remove" aria-hidden="true"></span>
        </div>
    }
}

/// Mount the benchmark page in `target`, for as long as the page lives.
#[wasm_bindgen]
pub fn start(target: &Node) {
    let table = Store::<Table>::default();
    std::mem::forget(mount(target, move || App::builder().table(table).build()));
}
