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

//! A list of columns which accepts dragged columns, such as `group_by` or a
//! window's partition.

use std::collections::HashSet;
use std::rc::Rc;

use perspective_ui::{Dyn, NodeRef, Scope, View, component, html, untracked};
use web_sys::{DragEvent, MouseEvent};

use super::column_dropdown::{ColumnDropDownElement, InPlaceColumn};
use super::column_views::{EmptyColumn, InvalidColumn, TypeIcon, icon_name};
use crate::presentation::Presentation;
use crate::ui::dragdrop::{drag_enter, drag_leave, rearm_safari_flag};
use crate::ui::intl_slug;
use crate::utils::DragTarget;

/// A [`DragDropList`] interaction, which the parent converts to its own
/// message via `From`.
pub enum DragListEvent {
    DragEnter(DragTarget, usize),
    DragLeave(DragTarget),
    Close(DragTarget, usize),
    Create(DragTarget, InPlaceColumn),
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Slot {
    /// An item, keyed by its place in the list.
    Item(usize, String),

    /// The preview of where a dragged column would go.
    Preview,
}

#[derive(Clone, PartialEq)]
struct Layout {
    slots: Vec<Slot>,
    invalid: bool,
    show_empty: bool,
}

#[derive(Clone)]
struct List {
    target: DragTarget,
    presentation: Presentation,
    items: Dyn<Vec<String>>,
    duplicates: Dyn<Option<Vec<bool>>>,
    is_dragover: Dyn<Option<(usize, String)>>,
    is_invalid: Dyn<bool>,
    allow_duplicates: bool,
    single_slot: bool,
}

impl List {
    fn is_self_move(&self) -> bool {
        self.presentation
            .get_drag_target()
            .is_some_and(|x| x == self.target)
    }

    fn layout(&self) -> Layout {
        let items = self.items.get();
        let dragover = self.is_dragover.get();
        let is_invalid = self.is_invalid.get();
        let mut slots = items
            .iter()
            .cloned()
            .enumerate()
            .map(|(index, item)| Slot::Item(index, item))
            .collect::<Vec<_>>();

        if self.single_slot {
            let invalid = is_invalid && dragover.is_some();
            if dragover.is_some() && !self.is_self_move() && !invalid {
                slots = vec![Slot::Preview];
            } else {
                slots.truncate(1);
            }

            return Layout {
                slots,
                invalid,
                show_empty: items.is_empty() && dragover.is_none(),
            };
        }

        let mut valid_duplicate = false;
        let invalid = if is_invalid && dragover.is_some() {
            true
        } else if let Some((index, column)) = &dragover {
            let index = *index;
            let is_append = index == slots.len();
            let is_self_move = self.is_self_move();
            let flags = self.duplicates.get();
            let duplicate = slots.iter().position(|x| match x {
                Slot::Item(at, item) => {
                    item == column && flags.as_ref().is_none_or(|x| x.get(*at) == Some(&true))
                },
                Slot::Preview => false,
            });

            valid_duplicate = duplicate.is_some() && !self.allow_duplicates;
            if let Some(duplicate) = duplicate
                && !is_append
                && (!self.allow_duplicates || is_self_move)
            {
                slots.remove(duplicate);
            }

            if index < slots.len() {
                slots.insert(index, Slot::Preview);
                false
            } else if (!is_append && !self.allow_duplicates)
                || ((!is_append || !is_self_move) && (duplicate.is_none() || self.allow_duplicates))
            {
                slots.push(Slot::Preview);
                false
            } else {
                true
            }
        } else {
            false
        };

        Layout {
            slots,
            invalid,
            show_empty: dragover.is_none() | (!invalid && valid_duplicate),
        }
    }
}

#[component]
pub fn DragDropList(
    name: &'static str,
    target: DragTarget,
    presentation: Presentation,
    column_dropdown: ColumnDropDownElement,
    exclude: Dyn<HashSet<String>>,
    items: Dyn<Vec<String>>,
    row: Rc<dyn Fn(usize, String) -> View>,
    on_event: Rc<dyn Fn(DragListEvent)>,
    is_dragover: Dyn<Option<(usize, String)>>,
    duplicates: Option<Dyn<Option<Vec<bool>>>>,
    disabled: Option<Dyn<bool>>,
    is_invalid: Option<Dyn<bool>>,
    allow_duplicates: Option<bool>,
    single_slot: Option<bool>,
    role_label: Option<Dyn<Option<String>>>,
) -> View {
    let duplicates = duplicates.unwrap_or_default();
    let disabled = disabled.unwrap_or_default();
    let is_invalid = is_invalid.unwrap_or_default();
    let allow_duplicates = allow_duplicates.unwrap_or_default();
    let single_slot = single_slot.unwrap_or_default();
    let role_label = role_label.unwrap_or_default();

    let scope = Scope::current();
    let shown = scope.state(untracked(|| is_dragover.get()));
    scope.effect({
        let shown = shown.clone();
        move || {
            let next = is_dragover.get();
            let shown = shown.clone();
            wasm_bindgen_futures::spawn_local(async move { shown.set(next) });
        }
    });

    let is_dragover = Dyn::new(move || shown.value());
    let list = List {
        target,
        presentation: presentation.clone(),
        items: items.clone(),
        duplicates,
        is_dragover: is_dragover.clone(),
        is_invalid,
        allow_duplicates,
        single_slot,
    };

    let layout = Dyn::new(move || list.layout());
    let zone = NodeRef::default();
    let enter = drag_enter(&zone, {
        let on_event = on_event.clone();
        move || {
            on_event(DragListEvent::DragEnter(
                target,
                untracked(|| items.get().len()),
            ))
        }
    });

    let leave = drag_leave(&zone, {
        let on_event = on_event.clone();
        move || on_event(DragListEvent::DragLeave(target))
    });

    let over = {
        let presentation = presentation.clone();
        move |event: DragEvent| presentation.notify_drag_over(&event)
    };

    let dropped = move |event: DragEvent| presentation.notify_drop(&event);
    let style = move || {
        role_label.get().map(|role| {
            let slug = intl_slug(&role);
            format!(
                "--psp-label--pivot--content: var(--psp-label--role--{slug}--content, \
                 \"{role}\"); --psp-label--pivot-secondary--display: inline-block"
            )
        })
    };

    let total: Rc<dyn Fn()> = Rc::new({
        let on_event = on_event.clone();
        move || on_event(DragListEvent::Close(target, 0))
    });

    let create: Rc<dyn Fn(InPlaceColumn)> = Rc::new({
        let on_event = on_event.clone();
        move |column| on_event(DragListEvent::Create(target, column))
    });

    let env = Env {
        target,
        layout: layout.clone(),
        row,
        on_event,
        zone: zone.clone(),
        single_slot,
    };

    let slots = layout.clone();
    let empty = layout.clone();
    let invalid = layout;
    let is_total = move || disabled.get() && is_dragover.get().is_none();

    html! {
        <div class="rrow">
            <div
                id={name}
                style={style()}
                ondragover={over}
                ondragenter={enter.clone()}
                ondragleave={leave.clone()}
                ref={zone.clone()}
                ondrop={dropped}
            >
                <div class="psp-text-field">
                    <ul for={name} class={"psp-text-field__input"}>
                        for slot in slots.get().slots {
                            {..slot_view(slot, &env)}
                        }
                        if is_total() {
                            <div class="pivot-column">
                                <div class="pivot-column-border pivot-column-total">
                                    <span class="drag-handle icon" />
                                    <TypeIcon ty={|| {
                                        icon_name(perspective_client::config::ColumnType::Integer)
                                    }} />
                                    <span class="column_name">"TOTAL"</span>
                                </div>
                                <span
                                    onmousedown={
                                        let total = total.clone();
                                        move |event: MouseEvent| {
                                            if event.button() == 0 {
                                                total();
                                            }
                                        }
                                    }
                                    class="toggle-mode is_column_active"
                                />
                            </div>
                        } else if empty.get().show_empty {
                            <EmptyColumn
                                column_dropdown={column_dropdown.clone()}
                                exclude={exclude.clone()}
                                on_select={create.clone()}
                            />
                        } else if invalid.get().invalid {
                            <InvalidColumn />
                        }
                    </ul>
                    <label for={name} class={"pivot-selector-label"} />
                </div>
            </div>
        </div>
    }
}

#[derive(Clone)]
struct Env {
    target: DragTarget,
    layout: Dyn<Layout>,
    row: Rc<dyn Fn(usize, String) -> View>,
    on_event: Rc<dyn Fn(DragListEvent)>,
    zone: NodeRef,
    single_slot: bool,
}

fn slot_view(slot: Slot, env: &Env) -> View {
    let Env {
        target,
        layout,
        row,
        on_event,
        zone,
        single_slot,
    } = env.clone();

    let position = Dyn::new({
        let slot = slot.clone();
        move || {
            layout
                .get()
                .slots
                .iter()
                .position(|x| *x == slot)
                .unwrap_or_default()
        }
    });

    let enter = {
        let on_event = on_event.clone();
        let position = position.clone();
        move |event: DragEvent| {
            event.stop_propagation();
            event.prevent_default();
            rearm_safari_flag(&event, &zone);
            let index = if single_slot {
                0
            } else {
                untracked(|| position.get())
            };

            on_event(DragListEvent::DragEnter(target, index));
        }
    };

    match slot {
        Slot::Preview => html! {
            <div ondragenter={enter.clone()} class="pivot-column">
                <div class="config-drop" />
            </div>
        },
        Slot::Item(at, item) => {
            let close = move |event: MouseEvent| {
                if event.button() == 0 {
                    let index = if single_slot {
                        0
                    } else {
                        untracked(|| position.get())
                    };

                    on_event(DragListEvent::Close(target, index));
                }
            };

            html! {
                <div ondragenter={enter.clone()} class="pivot-column">
                    {..row(at, item)}
                    <span onmousedown={close.clone()} class="row_close" />
                </div>
            }
        },
    }
}
