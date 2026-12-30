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

//! The editor of a palette's swatches.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use perspective_ui::{Dyn, NodeRef, Scope, View, after_commit, component, html, untracked};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlInputElement, InputEvent, MouseEvent, PointerEvent};

use crate::ui::form::ResetButton;
use crate::ui::widgets::IntlLabel;

const DRAG_THRESHOLD_PX: f64 = 4.0;

#[derive(Clone, Copy)]
struct Press {
    pointer_id: i32,
    x: i32,
    y: i32,
    from: usize,
}

fn event_index(target: &Element) -> Option<usize> {
    target
        .get_attribute("data-index")
        .and_then(|x| x.parse::<usize>().ok())
}

fn insertion_index(centers: &[(f64, f64)], x: f64, y: f64) -> usize {
    let nearest = centers
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let da = (a.0 - x).hypot(a.1 - y);
            let db = (b.0 - x).hypot(b.1 - y);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(index, _)| index);

    match nearest {
        Some(index) if x < centers[index].0 => index,
        Some(index) => index + 1,
        None => 0,
    }
}

fn reordered<T: Clone>(values: &[T], from: usize, insert: usize) -> Option<Vec<T>> {
    if from >= values.len() || insert > values.len() || insert == from || insert == from + 1 {
        return None;
    }

    let mut next = values.to_vec();
    let color = next.remove(from);
    let at = if insert > from { insert - 1 } else { insert };
    next.insert(at, color);
    Some(next)
}

fn slot_from_display(slot: usize, shown_at: usize, from: usize) -> usize {
    let shown = if slot > shown_at { slot - 1 } else { slot };
    match shown.cmp(&from) {
        std::cmp::Ordering::Less => shown,
        std::cmp::Ordering::Greater => shown + 1,
        std::cmp::Ordering::Equal => from,
    }
}

fn swatch_centers(container: &Element) -> Vec<(f64, f64, usize)> {
    let Ok(nodes) = container.query_selector_all(".palette-swatch") else {
        return vec![];
    };

    (0..nodes.length())
        .filter_map(|i| nodes.get(i))
        .filter_map(|node| node.dyn_into::<Element>().ok())
        .filter_map(|el| {
            let index = event_index(&el)?;
            let rect = el.get_bounding_client_rect();
            Some((
                rect.left() + rect.width() / 2.0,
                rect.top() + rect.height() / 2.0,
                index,
            ))
        })
        .collect()
}

fn target(event: &web_sys::Event) -> Option<Element> {
    event.target().and_then(|x| x.dyn_into::<Element>().ok())
}

#[component]
pub fn PaletteSelector(
    values: Dyn<Vec<String>>,
    on_change: Rc<dyn Fn(Vec<String>)>,
    on_reset: Rc<dyn Fn()>,
    is_modified: Dyn<bool>,
    max: Dyn<Option<usize>>,
    label: String,
) -> View {
    let scope = Scope::current();

    let swatches = NodeRef::default();
    let open_index = Rc::new(Cell::new(None::<usize>));
    let press = Rc::new(RefCell::new(None::<Press>));
    let drag = scope.state(None::<(usize, usize)>);
    let suppress_click = Rc::new(Cell::new(false));
    let current = {
        let values = values.clone();
        Rc::new(move || untracked(|| values.get()))
    };

    let on_input: Rc<dyn Fn(InputEvent)> = Rc::new({
        let current = current.clone();
        let on_change = on_change.clone();
        move |event| {
            let Some(input) = event
                .target()
                .map(|x| x.unchecked_into::<HtmlInputElement>())
            else {
                return;
            };

            let mut next = current();
            if let Some(slot) = event_index(&input).and_then(|x| next.get_mut(x)) {
                *slot = input.value();
                on_change(next);
            }
        }
    });

    let on_remove: Rc<dyn Fn(MouseEvent)> = Rc::new({
        let current = current.clone();
        let on_change = on_change.clone();
        move |event| {
            let mut next = current();
            if let Some(index) = target(&event).and_then(|x| event_index(&x))
                && next.len() > 1
                && index < next.len()
            {
                next.remove(index);
                on_change(next);
            }
        }
    });

    let on_add: Rc<dyn Fn()> = Rc::new({
        let current = current.clone();
        let on_change = on_change.clone();
        let max = max.clone();
        let open_index = open_index.clone();
        move || {
            let mut next = current();
            if untracked(|| max.get()).is_none_or(|max| next.len() < max)
                && let Some(last) = next.last().cloned()
            {
                open_index.set(Some(next.len()));
                next.push(last);
                on_change(next);
            }
        }
    });

    let on_pointerdown = {
        let press = press.clone();
        let suppress_click = suppress_click.clone();
        move |event: PointerEvent| {
            if event.button() != 0 {
                return;
            }

            let Some(target) = target(&event) else {
                return;
            };

            if target.class_list().contains("palette-swatch-remove") {
                return;
            }

            let Some(from) = target
                .closest(".palette-swatch")
                .ok()
                .flatten()
                .and_then(|x| event_index(&x))
            else {
                return;
            };

            suppress_click.set(false);
            *press.borrow_mut() = Some(Press {
                pointer_id: event.pointer_id(),
                x: event.client_x() as i32,
                y: event.client_y() as i32,
                from,
            });
        }
    };

    let on_pointermove = {
        let press = press.clone();
        let drag = drag.clone();
        let swatches = swatches.clone();
        let suppress_click = suppress_click.clone();
        move |event: PointerEvent| {
            let Some(pressed) = *press.borrow() else {
                return;
            };

            if pressed.pointer_id != event.pointer_id() {
                return;
            }

            let Some(container) = swatches.cast::<Element>() else {
                return;
            };

            let dragged = untracked(|| drag.value());
            if dragged.is_none() {
                let dx = (event.client_x() as i32 - pressed.x) as f64;
                let dy = (event.client_y() as i32 - pressed.y) as f64;
                if dx.hypot(dy) < DRAG_THRESHOLD_PX {
                    return;
                }

                let _ = container.set_pointer_capture(pressed.pointer_id);
                suppress_click.set(true);
            }

            let shown = swatch_centers(&container);
            let Some(shown_at) = shown
                .iter()
                .position(|(_, _, index)| *index == pressed.from)
            else {
                return;
            };

            let centers = shown.iter().map(|(x, y, _)| (*x, *y)).collect::<Vec<_>>();
            let slot = insertion_index(&centers, event.client_x(), event.client_y());
            let insert = slot_from_display(slot, shown_at, pressed.from);
            if dragged != Some((pressed.from, insert)) {
                drag.set(Some((pressed.from, insert)));
            }
        }
    };

    let on_pointerup = {
        let press = press.clone();
        let drag = drag.clone();
        let on_change = on_change.clone();
        move |event: PointerEvent| {
            if press
                .borrow()
                .is_none_or(|x| x.pointer_id != event.pointer_id())
            {
                return;
            }

            *press.borrow_mut() = None;
            if let Some((from, insert)) = untracked(|| drag.value()) {
                drag.set(None);
                if let Some(next) = reordered(&current(), from, insert) {
                    on_change(next);
                }
            }
        }
    };

    let on_pointercancel = {
        let drag = drag.clone();
        move |_: PointerEvent| {
            *press.borrow_mut() = None;
            drag.set(None);
        }
    };

    let display = Dyn::new({
        let values = values.clone();
        let drag = drag.clone();
        move || {
            let identity = (0..values.get().len()).collect::<Vec<_>>();
            drag.value()
                .and_then(|(from, insert)| reordered(&identity, from, insert))
                .unwrap_or(identity)
        }
    });

    let can_add = {
        let values = values.clone();
        move || max.get().is_none_or(|max| values.get().len() < max)
    };

    let dragging = drag.clone();
    let classes = drag;
    let view = {
        let swatches = swatches.clone();
        let values = values.clone();
        html! {
            <IntlLabel name={label} />
            <div class="color-gradient-container palette-selector">
                <div
                    ref={swatches}
                    onpointerdown={on_pointerdown}
                    onpointermove={on_pointermove}
                    onpointerup={on_pointerup.clone()}
                    onpointercancel={on_pointercancel}
                    class={if classes.value().is_some() {
                        "palette-swatches reordering"
                    } else {
                        "palette-swatches"
                    }}
                >
                    for index in display.get() {
                        <div
                            data-index={index.to_string()}
                            class={if dragging.value().is_some_and(|(from, _)| from == index) {
                                "palette-swatch dragging"
                            } else {
                                "palette-swatch"
                            }}
                        >
                            <input
                                type="color"
                                prop:value={values.get().get(index).cloned().unwrap_or_default()}
                                data-index={index.to_string()}
                                oninput={
                                    let on_input = on_input.clone();
                                    move |event: InputEvent| on_input(event)
                                }
                                onclick={
                                    let suppress_click = suppress_click.clone();
                                    move |event: MouseEvent| {
                                        if suppress_click.replace(false) {
                                            event.prevent_default();
                                        }
                                    }
                                }
                                class={"parameter"}
                            />
                            if values.get().len() > 1 {
                                <span
                                    data-index={index.to_string()}
                                    onclick={
                                        let on_remove = on_remove.clone();
                                        move |event: MouseEvent| on_remove(event)
                                    }
                                    class={"palette-swatch-remove"}
                                />
                            }
                        </div>
                    }
                    if can_add() {
                        <span
                            onclick={
                                let on_add = on_add.clone();
                                move |_: MouseEvent| on_add()
                            }
                            class="palette-add"
                        />
                    }
                </div>
                <ResetButton is_modified={is_modified} on_reset={on_reset.clone()} />
            </div>
        }
    };

    scope.effect(move || {
        values.get();
        let open_index = open_index.clone();
        let swatches = swatches.clone();
        after_commit(move || {
            let Some(index) = open_index.get() else {
                return;
            };

            let input = swatches
                .cast::<Element>()
                .and_then(|x| {
                    x.query_selector(&format!("input[data-index=\"{index}\"]"))
                        .ok()
                        .flatten()
                })
                .and_then(|x| x.dyn_into::<HtmlInputElement>().ok());

            if let Some(input) = input {
                open_index.set(None);
                let _ = input.focus();
                if input.show_picker().is_err() {
                    input.click();
                }
            }
        });
    });

    view
}
