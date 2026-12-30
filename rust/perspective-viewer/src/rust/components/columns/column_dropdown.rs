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

use perspective_client::clone;
use perspective_client::config::Expression;
use web_sys::*;

use crate::session::Session;
use crate::utils::*;
use crate::*;

/// A column or new expression picked from the column dropdown.
#[derive(Clone, Debug, PartialEq)]
pub enum InPlaceColumn {
    Column(String),
    Expression(Expression<'static>),
}

/// Shared state for the column dropdown, updated imperatively.
#[derive(Default)]
pub struct ColumnDropDownState {
    pub values: Vec<InPlaceColumn>,
    pub selected: usize,
    pub width: f64,
    pub on_select: Option<Callback<InPlaceColumn>>,
    pub target: Option<HtmlElement>,
    pub no_results: bool,
}

/// A clonable handle for the column dropdown shared state.
#[derive(Clone)]
pub struct ColumnDropDownElement {
    pub(crate) state: Rc<RefCell<ColumnDropDownState>>,
    session: Session,
    pub(crate) notify: Rc<PubSub<()>>,
}

impl PartialEq for ColumnDropDownElement {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.state, &other.state)
    }
}

impl ColumnDropDownElement {
    pub fn new(session: Session) -> Self {
        Self {
            state: Default::default(),
            session,
            notify: Rc::default(),
        }
    }

    pub fn autocomplete(
        &self,
        target: HtmlInputElement,
        exclude: HashSet<String>,
        callback: Callback<InPlaceColumn>,
    ) -> Option<()> {
        let input = target.value();
        let small_input = input.to_lowercase();
        let mut values: Vec<InPlaceColumn> = vec![];
        {
            let metadata = self.session.metadata();
            for col in metadata.get_table_columns()? {
                if !exclude.contains(col) && col.to_lowercase().contains(&small_input) {
                    values.push(InPlaceColumn::Column(col.to_owned()));
                }
            }

            for col in metadata.get_expression_columns() {
                if !exclude.contains(col) && col.to_lowercase().contains(&small_input) {
                    values.push(InPlaceColumn::Column(col.to_owned()));
                }
            }
        }

        let width = target.get_bounding_client_rect().width();
        let target_elem: HtmlElement = target.clone().into();

        // Publish the synchronous matches immediately, *before* any async
        // work, so the dropdown and `item_select` always reflect the latest
        // keystroke rather than whichever async continuation happens to
        // resolve last.
        {
            let mut s = self.state.borrow_mut();
            s.values = values;
            s.selected = 0;
            s.width = width;
            s.on_select = Some(callback);
            s.target = Some(target_elem);
            s.no_results = s.values.is_empty();
        }
        self.notify.emit(());

        if !exclude.contains(&input) {
            clone!(self.state, self.session, self.notify);
            ApiFuture::spawn(async move {
                let is_expr = crate::queries::validate_expr(&session, &input)
                    .await?
                    .is_none();
                if is_expr && target.value() == input {
                    let mut s = state.borrow_mut();
                    s.values.push(InPlaceColumn::Expression(Expression::new(
                        None,
                        input.into(),
                    )));
                    s.no_results = false;
                    drop(s);
                    notify.emit(());
                }
                Ok(())
            });
        }

        Some(())
    }

    pub fn item_select(&self) {
        let state = self.state.borrow();
        if let Some(value) = state.values.get(state.selected)
            && let Some(ref cb) = state.on_select
        {
            cb.emit(value.clone());
        }
    }

    pub fn item_down(&self) {
        let mut state = self.state.borrow_mut();
        state.selected += 1;
        if state.selected >= state.values.len() {
            state.selected = 0;
        }

        drop(state);
        self.notify.emit(());
    }

    pub fn item_up(&self) {
        let mut state = self.state.borrow_mut();
        if state.selected < 1 {
            state.selected = state.values.len();
        }

        state.selected -= 1;
        drop(state);
        self.notify.emit(());
    }

    pub fn hide(&self) -> ApiResult<()> {
        self.state.borrow_mut().target = None;
        self.notify.emit(());
        Ok(())
    }
}
