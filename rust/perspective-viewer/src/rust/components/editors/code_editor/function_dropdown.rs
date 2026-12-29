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

//! The function-name completion list of the code editor.

use std::rc::Rc;

use perspective_client::config::{COMPLETIONS, CompletionItemSuggestion};
use perspective_ui::{Scope, State, Store, Value, View, component, html, untracked};
use web_sys::{HtmlElement, MouseEvent};

use crate::components::style::StyleSurface;
use crate::ui::modal::Modal;

/// The list's state, shared by the editor which drives it and the modal which
/// shows it.
#[derive(Clone)]
pub struct FunctionDropDown {
    values: State<Rc<Vec<CompletionItemSuggestion>>>,
    selected: State<usize>,
    target: State<Option<HtmlElement>>,

    /// Where the target was when the list was last asked for.
    at: State<(i32, i32)>,
}

impl Default for FunctionDropDown {
    fn default() -> Self {
        Self {
            values: Store::new(Value(Rc::default())),
            selected: Store::new(Value(0)),
            target: Store::new(Value(None)),
            at: Store::new(Value((0, 0))),
        }
    }
}

impl FunctionDropDown {
    pub fn autocomplete(&self, input: &str, target: HtmlElement) {
        let values = filter_values(input);
        untracked(|| {
            if values.is_empty() {
                self.hide();
            } else {
                if self.target.value().is_none() || *self.values.value() != values {
                    self.selected.set(0);
                }

                let rect = target.get_bounding_client_rect();
                self.at.set((rect.left() as i32, rect.top() as i32));
                self.values.set(Rc::new(values));
                self.target.set(Some(target));
            }
        });
    }

    /// The highlighted suggestion, if the list is open.
    pub fn selected(&self) -> Option<CompletionItemSuggestion> {
        untracked(|| {
            self.target.value()?;
            self.values.value().get(self.selected.value()).copied()
        })
    }

    pub fn item_down(&self) {
        self.step(1);
    }

    pub fn item_up(&self) {
        self.step(-1);
    }

    fn step(&self, delta: isize) {
        untracked(|| {
            let len = self.values.value().len() as isize;
            if len > 0 {
                let next = (self.selected.value() as isize + delta).rem_euclid(len);
                self.selected.set(next as usize);
            }
        });
    }

    pub fn hide(&self) {
        self.target.set(None);
    }
}

#[component]
pub fn FunctionDropDownModal(
    element: FunctionDropDown,
    on_select: Rc<dyn Fn(CompletionItemSuggestion)>,
) -> View {
    let scope = Scope::current();
    scope.on_cleanup({
        let element = element.clone();
        move || element.hide()
    });

    let close: Rc<dyn Fn()> = Rc::new({
        let element = element.clone();
        move || element.hide()
    });

    let target = element.target.clone();
    let values = element.values.clone();
    let selected = element.selected.clone();
    let at = element.at;
    html! {
        <Modal
            tag="perspective-dropdown"
            sheet={StyleSurface::FunctionDropdown.static_sheet()}
            target={move || target.value()}
            follow={
                let values = values.clone();
                let selected = selected.clone();
                move || {
                    values.value();
                    selected.value();
                    at.value();
                }
            }
            own_focus={false}
            on_close={close.clone()}
        >
            <FunctionDropDownList
                values={values.clone()}
                selected={selected.clone()}
                on_select={on_select.clone()}
            />
        </Modal>
    }
}

#[component]
fn FunctionDropDownList(
    values: State<Rc<Vec<CompletionItemSuggestion>>>,
    selected: State<usize>,
    on_select: Rc<dyn Fn(CompletionItemSuggestion)>,
) -> View {
    html! {
        for index in 0..values.value().len() {
            <div
                onmousedown={
                    let values = values.clone();
                    let on_select = on_select.clone();
                    move |event: MouseEvent| {
                        event.prevent_default();
                        let value = untracked(|| values.value().get(index).copied());
                        if let Some(value) = value {
                            on_select(value);
                        }
                    }
                }
                class={(selected.value() == index).then_some("selected")}
            >
                <span style="font-weight:500">
                    { values.value().get(index).map(|x| x.label) }
                </span>
                <br />
                <span style="padding-left:12px">
                    { values.value().get(index).map(|x| x.documentation) }
                </span>
            </div>
        }
    }
}

fn filter_values(input: &str) -> Vec<CompletionItemSuggestion> {
    let input = input.to_lowercase();
    COMPLETIONS
        .iter()
        .filter(|x| x.label.to_lowercase().starts_with(&input))
        .cloned()
        .collect::<Vec<_>>()
}
