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
use std::collections::HashSet;
use std::rc::Rc;

use perspective_client::config::*;
use perspective_ui::{Dyn, Memo, NodeRef, Scope, View, after_commit, component, html, untracked};
use wasm_bindgen::JsCast;
use web_sys::*;

use super::filter_dropdown::FilterDropDownElement;
use crate::components::columns::column_views::{TypeIcon, drag_end, drag_start, icon_name};
use crate::components::settings_panel::Engines;
use crate::components::settings_panel::column_selector::held;
use crate::format::{date_input_value, parse_date_input_value};
use crate::plugin_utils::{datetime_input_value, parse_datetime_input_value};
use crate::presentation::Presentation;
use crate::renderer::*;
use crate::session::*;
use crate::tasks::apply_and_render;
use crate::ui::form::{Select, SelectEntry};
use crate::utils::*;

/// The filter a message acts on.
struct FilterColumnProps {
    filter: Filter,
    idx: usize,
    filter_dropdown: FilterDropDownElement,
    on_keydown: Callback<String>,

    /// The time zone the active plugin shows this filter's column in.
    time_zone: String,
    session: Session,
    renderer: Renderer,
}

#[derive(Debug)]
pub enum FilterColumnMsg {
    FilterInput((usize, String), String),
    Close,
    FilterOpSelect(String),
    FilterKeyDown(u32),
}

fn update(props: &FilterColumnProps, input_ref: &NodeRef, msg: FilterColumnMsg) {
    match msg {
        FilterColumnMsg::FilterInput(column, input) => {
            let Some(target) = input_ref.cast::<HtmlInputElement>() else {
                return;
            };

            let input = if props.get_current_filter_type() == Some(ColumnType::Boolean) {
                if target.checked() {
                    "true".to_owned()
                } else {
                    "false".to_owned()
                }
            } else {
                input
            };

            if props.is_suggestable() {
                props.filter_dropdown.autocomplete(
                    column,
                    if props.filter.op() == "in" || props.filter.op() == "not in" {
                        input.split(',').next_back().unwrap().to_owned()
                    } else {
                        input.clone()
                    },
                    HashSet::new(),
                    target.unchecked_into(),
                    props.on_keydown.clone(),
                );
            }

            props.update_filter_input(input);
        },
        FilterColumnMsg::FilterKeyDown(40) => {
            if props.is_suggestable() {
                props.filter_dropdown.item_down();
                props.filter_dropdown.item_select();
            }
        },
        FilterColumnMsg::FilterKeyDown(38) => {
            if props.is_suggestable() {
                props.filter_dropdown.item_up();
                props.filter_dropdown.item_select();
            }
        },
        FilterColumnMsg::Close => props.filter_dropdown.reset(),
        FilterColumnMsg::FilterKeyDown(13) => {
            if props.is_suggestable() {
                props.filter_dropdown.item_select();
                props.filter_dropdown.dismiss();
            }
        },
        FilterColumnMsg::FilterKeyDown(_) => {},
        FilterColumnMsg::FilterOpSelect(op) => props.update_filter_op(props.idx, op),
    }
}

/// What a filter's controls share.
#[derive(Clone)]
struct Control {
    idx: usize,
    column: String,
    engines: Dyn<Engines>,
    filter: Memo<Filter>,
    props: Rc<dyn Fn() -> FilterColumnProps>,
    input: Memo<String>,
    input_ref: NodeRef,
}

impl Control {
    fn send(&self, msg: FilterColumnMsg) {
        update(&untracked(|| (self.props)()), &self.input_ref, msg)
    }

    /// The text the filter's value is shown as, read again whenever the view
    /// config or the table's columns change.
    fn shown_input(&self) -> String {
        let store = self.engines.get().session.store().clone();
        store.config();
        store.metadata();
        self.input.get()
    }
}

/// A control for a single filter condition.
#[component]
pub fn FilterColumn(
    idx: usize,
    column: String,
    engines: Dyn<Engines>,
    presentation: Presentation,
    filter_dropdown: FilterDropDownElement,
    on_keydown: Rc<dyn Fn(String)>,
) -> View {
    let scope = Scope::current();
    let found = held(&scope, {
        let engines = engines.clone();
        move || {
            let config = engines.get().session.store().config();
            config.filter.get(idx).cloned()
        }
    });

    let Some(filter) = found else {
        return View::default();
    };

    let col_type = scope.memo({
        let engines = engines.clone();
        let column = column.clone();
        move || {
            let metadata = engines.get().session.store().metadata();
            metadata.get_column_table_type(&column)
        }
    });

    let time_zone = scope.memo({
        let engines = engines.clone();
        let column = column.clone();
        let col_type = col_type.clone();
        move || {
            let Engines { session, renderer } = engines.get();
            let config = session.store().config();
            let columns_config = renderer.store().columns_config();
            renderer.store().config();
            if col_type.get() == Some(ColumnType::Datetime) {
                let stored = columns_config.get(&column);
                renderer.column_time_zone(&config, &session, &column, stored)
            } else {
                String::new()
            }
        }
    });

    let props: Rc<dyn Fn() -> FilterColumnProps> = Rc::new({
        let engines = engines.clone();
        let filter = filter.clone();
        let on_keydown = Callback::from(move |x| on_keydown(x));
        move || {
            let Engines { session, renderer } = engines.get();
            FilterColumnProps {
                filter: filter.get(),
                idx,
                filter_dropdown: filter_dropdown.clone(),
                on_keydown: on_keydown.clone(),
                time_zone: time_zone.get(),
                session,
                renderer,
            }
        }
    });

    let input = scope.memo({
        let last = RefCell::new(String::new());
        let props = props.clone();
        let col_type = col_type.clone();
        move || {
            col_type.get();
            if let Some(input) = props().get_filter_input() {
                *last.borrow_mut() = input;
            }

            last.borrow().clone()
        }
    });

    let control = Control {
        idx,
        column: column.clone(),
        engines: engines.clone(),
        filter: filter.clone(),
        props,
        input,
        input_ref: NodeRef::default(),
    };

    if untracked(|| col_type.get()) == Some(ColumnType::Boolean) {
        let control = control.clone();
        after_commit(move || {
            let props = untracked(|| (control.props)());
            props.update_filter_input(untracked(|| control.input.get()));
        });
    }

    let filter_ops = scope.memo({
        let col_type = col_type.clone();
        move || {
            let metadata = engines.get().session.store().metadata();
            let ops: Option<Vec<SelectEntry>> = try {
                get_filter_ops(&metadata, col_type.get()?)?
                    .into_iter()
                    .map(SelectEntry::Option)
                    .collect::<Vec<_>>()
            };

            Rc::new(ops.unwrap_or_default())
        }
    });

    let select: Rc<dyn Fn(usize)> = Rc::new({
        let control = control.clone();
        let filter_ops = filter_ops.clone();
        move |index| {
            let op = untracked(|| match filter_ops.get().get(index) {
                Some(SelectEntry::Option(op)) => Some(op.clone()),
                _ => None,
            });

            if let Some(op) = op {
                control.send(FilterColumnMsg::FilterOpSelect(op));
            }
        }
    });

    let icon = {
        let col_type = col_type.clone();
        move || icon_name(col_type.get().unwrap_or(ColumnType::Integer))
    };

    let selected = {
        let filter = filter.clone();
        move || filter.get().op().to_string()
    };

    let has_term = move || {
        let filter = filter.get();
        filter.op() != "is not null" && filter.op() != "is null"
    };

    let term_type = col_type;
    html! {
        <div
            draggable="true"
            ondragstart={drag_start(&presentation, column.clone(), DragTarget::Filter)}
            ondragend={drag_end(&presentation)}
            class="pivot-column-draggable"
        >
            <div class="pivot-column-border">
                <span class="drag-handle icon" />
                <TypeIcon ty={icon} />
                <span class="column_name">{ column.clone() }</span>
                <Select
                    class="filterop-selector"
                    is_autosize={true}
                    entries={move || filter_ops.get()}
                    selected={selected}
                    on_select={select.clone()}
                />
                if has_term() {
                    for col_type in Some(term_type.get()) {
                        {..term_view(col_type, &control)}
                    }
                }
            </div>
        </div>
    }
}

/// The input of a filter's value, by the type of its column.
fn term_view(col_type: Option<ColumnType>, control: &Control) -> View {
    let noderef = control.input_ref.clone();
    let idx = control.idx;
    let input = {
        let control = control.clone();
        move |event: Event| {
            let value = event
                .target()
                .unwrap()
                .unchecked_into::<HtmlInputElement>()
                .value();

            control.send(FilterColumnMsg::FilterInput(
                (idx, control.column.clone()),
                value,
            ))
        }
    };

    let keydown = {
        let control = control.clone();
        move |event: KeyboardEvent| control.send(FilterColumnMsg::FilterKeyDown(event.key_code()))
    };

    let value = {
        let control = control.clone();
        move || control.shown_input()
    };

    let type_class = match col_type {
        Some(ColumnType::Float) | Some(ColumnType::Integer) => "num-filter",
        Some(ColumnType::String) => "string-filter",
        _ => "",
    };

    let input_elem = match col_type {
        Some(ColumnType::Integer) => html! {
            <input
                type="number"
                placeholder="Value"
                step="1"
                ref={noderef}
                onkeydown={keydown}
                prop:value={value()}
                on:input={input}
                class="num-filter"
            />
        },
        Some(ColumnType::Float) => html! {
            <input
                type="number"
                placeholder="Value"
                ref={noderef}
                onkeydown={keydown}
                prop:value={value()}
                on:input={input}
                class="num-filter"
            />
        },
        Some(ColumnType::String) => {
            let focus = {
                let control = control.clone();
                move |_: FocusEvent| {
                    control.send(FilterColumnMsg::FilterInput(
                        (idx, control.column.clone()),
                        untracked(|| control.input.get()),
                    ))
                }
            };

            let blur = {
                let control = control.clone();
                move |_: FocusEvent| control.send(FilterColumnMsg::Close)
            };

            html! {
                <input
                    type="search"
                    size="4"
                    placeholder="Value"
                    spellcheck="false"
                    oninput="this.parentNode.dataset.value=this.value"
                    ref={noderef}
                    onkeydown={keydown}
                    onfocus={focus}
                    onblur={blur}
                    prop:value={value()}
                    on:input={input}
                    class="string-filter"
                />
            }
        },
        Some(ColumnType::Date) => html! {
            <input
                type="date"
                placeholder="Value"
                ref={noderef}
                onkeydown={keydown}
                prop:value={value()}
                on:input={input}
                class="date-filter"
            />
        },
        Some(ColumnType::Datetime) => html! {
            <input
                type="datetime-local"
                placeholder="Value"
                step="0.001"
                ref={noderef}
                onkeydown={keydown}
                prop:value={value()}
                on:input={input}
                class="datetime-filter"
            />
        },
        Some(ColumnType::Boolean) => {
            return html! {
                <input
                    type="checkbox"
                    ref={noderef}
                    prop:checked={value() == "true"}
                    on:input={input}
                    class="alternate"
                />
            };
        },
        None => View::default(),
    };

    let filter = control.filter.clone();
    html! {
        <label
            data-value={format!("{}", filter.get().term())}
            class={format!("input-sizer {}", type_class)}
        >
            {..input_elem}
        </label>
    }
}

/// Get the allowed `FilterOp`s for this filter.
fn get_filter_ops(metadata: &SessionMetadata, col_type: ColumnType) -> Option<Vec<String>> {
    let features = metadata.get_features()?;
    features
        .filter_ops
        .get(&(col_type as u32))
        .map(|x| x.options.clone())
}

impl FilterColumnProps {
    /// Does this filter item get a "suggestions" auto-complete modal?
    fn is_suggestable(&self) -> bool {
        (self.filter.op() == "=="
            || self.filter.op() == "!="
            || self.filter.op() == "in"
            || self.filter.op() == "not in")
            && self.get_filter_type(&self.filter) == Some(ColumnType::String)
    }

    fn get_current_filter_type(&self) -> Option<ColumnType> {
        self.get_filter_type(&self.filter)
    }

    /// Get this filter's type, e.g. the type of the column.
    fn get_filter_type(&self, filter: &Filter) -> Option<ColumnType> {
        let session = self.session.store().peek();
        session.metadata.get_column_table_type(filter.column())
    }

    fn get_filter_input(&self) -> Option<String> {
        let filter_type = self.get_current_filter_type()?;
        match (&filter_type, &self.filter.term()) {
            (ColumnType::Date, FilterTerm::Scalar(Scalar::Float(x))) => date_input_value(*x),
            (ColumnType::Datetime, FilterTerm::Scalar(Scalar::Float(x))) => {
                datetime_input_value(&self.time_zone, *x)
            },
            (ColumnType::Boolean, FilterTerm::Scalar(Scalar::Bool(x))) => {
                Some((if *x { "true" } else { "false" }).to_owned())
            },
            (ColumnType::Boolean, _) => Some("true".to_owned()),
            (_, x) => Some(format!("{x}")),
        }
    }

    /// Update the filter comparison operator.
    ///
    /// # Arguments
    /// - `op` The new `FilterOp`.
    fn update_filter_op(&self, idx: usize, op: String) {
        let mut filter = self.session.store().peek().config.filter.clone();
        let filter_column = &mut filter.get_mut(idx).expect("Filter on no column");
        *filter_column.op_mut() = op;
        let update = ViewConfigUpdate {
            filter: Some(filter),
            ..ViewConfigUpdate::default()
        };

        if let Ok(task) = apply_and_render(&self.session, &self.renderer, update) {
            spawn_owned("filter-column", task);
        }
    }

    /// Update the filter value from the string input read from the DOM.
    ///
    /// # Arguments
    /// - `val` The new filter value.
    fn update_filter_input(&self, val: String) {
        let mut filters = self.session.store().peek().config.filter.clone();
        let filter_column = &mut filters.get_mut(self.idx).expect("Filter on no column");
        let filter_input = if filter_column.op() == "in" || filter_column.op() == "not in" {
            Some(FilterTerm::Array(
                val.split(',')
                    .map(|x| Scalar::String(x.trim().to_owned()))
                    .collect(),
            ))
        } else {
            match self.get_current_filter_type() {
                Some(ColumnType::String) => Some(FilterTerm::Scalar(Scalar::String(val))),
                Some(ColumnType::Integer) => {
                    if val.is_empty() {
                        None
                    } else if let Ok(num) = val.parse::<f64>() {
                        Some(FilterTerm::Scalar(Scalar::Float(num.floor())))
                    } else {
                        None
                    }
                },
                Some(ColumnType::Float) => {
                    if val.is_empty() {
                        None
                    } else if let Ok(num) = val.parse::<f64>() {
                        Some(FilterTerm::Scalar(Scalar::Float(num)))
                    } else {
                        None
                    }
                },
                Some(ColumnType::Date) => {
                    parse_date_input_value(&val).map(|x| FilterTerm::Scalar(Scalar::String(x)))
                },
                Some(ColumnType::Datetime) => parse_datetime_input_value(&self.time_zone, &val)
                    .map(|x| FilterTerm::Scalar(Scalar::Float(x))),
                Some(ColumnType::Boolean) => Some(FilterTerm::Scalar(match val.as_str() {
                    "true" => Scalar::Bool(true),
                    _ => Scalar::Bool(false),
                })),
                _ => None,
            }
        };

        if let Some(input) = filter_input
            && &input != filter_column.term()
        {
            *filter_column.term_mut() = input;
            let update = ViewConfigUpdate {
                filter: Some(filters),
                ..ViewConfigUpdate::default()
            };

            if let Ok(task) = apply_and_render(&self.session, &self.renderer, update) {
                spawn_owned("filter-column", task);
            }
        }
    }
}
