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

use perspective_ui::{Dyn, Scope, State, View, component, html, untracked};
use web_sys::*;

use crate::components::style::StyleSurface;
use crate::session::Session;
use crate::ui::modal::Modal;
use crate::utils::*;
use crate::*;

/// The suggestion list while it is on screen, the only state a key may act on.
struct OpenState {
    values: Vec<String>,
    selected: usize,
    on_select: Callback<String>,
    target: HtmlElement,
}

#[derive(Default)]
enum FilterDropDownState {
    #[default]
    Hidden,
    Open(OpenState),
}

/// What the list shows once its column's values are known.
struct Request {
    input: String,
    exclude: HashSet<String>,
    target: HtmlElement,
    on_select: Callback<String>,
}

/// The one fetch in flight for `column`, and the latest request waiting on it.
struct Loading {
    column: (usize, String),
    request: Option<Request>,
}

#[derive(Clone)]
pub struct FilterDropDownElement {
    state: Rc<RefCell<FilterDropDownState>>,
    session: Session,
    column: Rc<RefCell<Option<(usize, String)>>>,
    all_values: Rc<RefCell<Option<Vec<String>>>>,
    loading: Rc<RefCell<Option<Loading>>>,
    notify: Rc<PubSub<()>>,
}

impl PartialEq for FilterDropDownElement {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.state, &other.state)
    }
}

impl FilterDropDownElement {
    pub fn new(session: Session) -> Self {
        Self {
            state: Default::default(),
            session,
            column: Default::default(),
            all_values: Default::default(),
            loading: Default::default(),
            notify: Rc::default(),
        }
    }

    /// Show the suggestions for `input`, fetching `column`'s values at most
    /// once and answering only the latest request made while they load.
    pub fn autocomplete(
        &self,
        column: (usize, String),
        input: String,
        exclude: HashSet<String>,
        target: HtmlElement,
        callback: Callback<String>,
    ) {
        let request = Request {
            input,
            exclude,
            target,
            on_select: callback,
        };

        if self.column.borrow().as_ref() == Some(&column) {
            return self.answer(request);
        }

        let is_loading = match &mut *self.loading.borrow_mut() {
            Some(loading) if loading.column == column => {
                loading.request = Some(request);
                true
            },
            loading => {
                *loading = Some(Loading {
                    column: column.clone(),
                    request: Some(request),
                });

                false
            },
        };

        if !is_loading {
            let this = self.clone();
            ApiFuture::spawn(async move {
                let fetched =
                    crate::queries::get_column_values(&this.session, column.1.clone()).await;

                let loading = this
                    .loading
                    .borrow_mut()
                    .take_if(|loading| loading.column == column);

                let Some(loading) = loading else {
                    return Ok(());
                };

                *this.all_values.borrow_mut() = Some(fetched?);
                *this.column.borrow_mut() = Some(column);
                if let Some(request) = loading.request {
                    this.answer(request);
                }

                Ok(())
            });
        }
    }

    fn answer(&self, request: Request) {
        let values = filter_values(&request.input, &self.all_values, &request.exclude);
        self.show(values, &request.input, request.target, request.on_select);
    }

    /// Open the list, or dismiss it when `input` is its one exact match.
    fn show(
        &self,
        values: Vec<String>,
        input: &str,
        target: HtmlElement,
        on_select: Callback<String>,
    ) {
        if values.len() == 1 && values[0] == input {
            self.dismiss();
        } else {
            *self.state.borrow_mut() = FilterDropDownState::Open(OpenState {
                values,
                selected: 0,
                on_select,
                target,
            });

            self.notify.emit(());
        }
    }

    /// Accept a visible list's highlighted suggestion; a hidden list has none.
    pub fn item_select(&self) {
        let selected = match &*self.state.borrow() {
            FilterDropDownState::Open(open) => open
                .values
                .get(open.selected)
                .map(|value| (value.clone(), open.on_select.clone())),
            FilterDropDownState::Hidden => None,
        };

        if let Some((value, on_select)) = selected {
            on_select.emit(value);
        }
    }

    pub fn item_down(&self) {
        self.step(1);
    }

    pub fn item_up(&self) {
        self.step(-1);
    }

    fn step(&self, delta: isize) {
        let moved = match &mut *self.state.borrow_mut() {
            FilterDropDownState::Open(open) if !open.values.is_empty() => {
                let len = open.values.len() as isize;
                open.selected = (open.selected as isize + delta).rem_euclid(len) as usize;
                true
            },
            _ => false,
        };

        if moved {
            self.notify.emit(());
        }
    }

    /// Close the list and drop any request still waiting on a fetch, keeping
    /// the column's values for the next keystroke.
    pub fn dismiss(&self) {
        if let Some(loading) = &mut *self.loading.borrow_mut() {
            loading.request = None;
        }

        *self.state.borrow_mut() = FilterDropDownState::Hidden;
        self.notify.emit(());
    }

    /// Close the list and forget the column so the next focus refetches it.
    pub fn reset(&self) {
        self.column.borrow_mut().take();
        self.all_values.borrow_mut().take();
        self.loading.borrow_mut().take();
        self.dismiss();
    }
}

/// What the popup shows, which is nothing while the list is hidden.
#[derive(Clone, Default, PartialEq)]
struct DropDown {
    target: Option<HtmlElement>,
    values: Vec<String>,
    selected: usize,
}

impl DropDown {
    fn read(element: &FilterDropDownElement) -> Self {
        match &*element.state.borrow() {
            FilterDropDownState::Open(open) => Self {
                target: Some(open.target.clone()),
                values: open.values.clone(),
                selected: open.selected,
            },
            FilterDropDownState::Hidden => Self::default(),
        }
    }
}

/// The popup of a [`FilterDropDownElement`].
#[component]
pub fn FilterDropDownPortal(element: FilterDropDownElement) -> View {
    let scope = Scope::current();
    let model = scope.state(DropDown::read(&element));
    let sub = element.notify.add_listener({
        let element = element.clone();
        let model = model.clone();
        move |()| model.set(DropDown::read(&element))
    });

    scope.on_cleanup(move || drop(sub));
    let target = model.clone();
    let on_close: Rc<dyn Fn()> = Rc::new({
        let element = element.clone();
        move || element.dismiss()
    });

    let is_empty = model.clone();
    let rows = model.clone();
    html! {
        <Modal
            tag="perspective-dropdown"
            sheet={StyleSurface::FilterDropdown.static_sheet()}
            target={move || target.value().target}
            own_focus={false}
            on_close={on_close.clone()}
        >
            if is_empty.value().values.is_empty() {
                <span class="no-results">"No Completions"</span>
            } else {
                for index in 0..rows.value().values.len() {
                    {..filter_drop_down_row(index, &model, &element)}
                }
            }
        </Modal>
    }
}

fn filter_drop_down_row(
    index: usize,
    model: &State<DropDown>,
    element: &FilterDropDownElement,
) -> View {
    let value = {
        let model = model.clone();
        Dyn::new(move || model.value().values.get(index).cloned())
    };

    let click = {
        let value = value.clone();
        let element = element.clone();
        move |_: MouseEvent| {
            let on_select = match &*element.state.borrow() {
                FilterDropDownState::Open(open) => Some(open.on_select.clone()),
                FilterDropDownState::Hidden => None,
            };

            if let (Some(value), Some(on_select)) = (untracked(|| value.get()), on_select) {
                on_select.emit(value);
            }
        }
    };

    let title = value.clone();
    let model = model.clone();
    html! {
        <span
            title={title.get()}
            onmousedown={click}
            class={(model.value().selected == index).then_some("selected")}
        >
            { value.get() }
        </span>
    }
}

fn filter_values(
    input: &str,
    values: &Rc<RefCell<Option<Vec<String>>>>,
    exclude: &HashSet<String>,
) -> Vec<String> {
    let input = input.to_lowercase();
    if let Some(values) = &*values.borrow() {
        values
            .iter()
            .filter(|x| x.to_lowercase().contains(&input) && !exclude.contains(x.as_str()))
            .take(10)
            .cloned()
            .collect::<Vec<String>>()
    } else {
        vec![]
    }
}
