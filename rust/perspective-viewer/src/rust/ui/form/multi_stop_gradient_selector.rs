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

//! The editor of a gradient's stops.

use std::rc::Rc;

use perspective_ui::{Dyn, NodeRef, Scope, View, component, html, untracked};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlInputElement, InputEvent, MouseEvent, PointerEvent};

use crate::ui::form::ResetButton;
use crate::ui::widgets::IntlLabel;
use crate::utils::{GradientStopSpec, canonicalize_gradient_stops};

fn event_index(target: &Element) -> Option<usize> {
    target
        .get_attribute("data-index")
        .and_then(|x| x.parse::<usize>().ok())
}

fn parse_hex_color(color: &str) -> Option<(f64, f64, f64)> {
    let hex = color.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }

    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some((r as f64, g as f64, b as f64))
}

fn sample_gradient_hex(stops: &[GradientStopSpec], t: f64) -> String {
    let Some(first) = stops.first() else {
        return "#000000".to_owned();
    };

    if t <= first.offset {
        return first.color.clone();
    }

    let last = stops.last().unwrap();
    if t >= last.offset {
        return last.color.clone();
    }

    for pair in stops.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if t > b.offset {
            continue;
        }

        let span = b.offset - a.offset;
        let u = if span > 0.0 {
            (t - a.offset) / span
        } else {
            0.0
        };
        let nearer = if u < 0.5 { a } else { b };
        let (Some((ar, ag, ab)), Some((br, bg, bb))) =
            (parse_hex_color(&a.color), parse_hex_color(&b.color))
        else {
            return nearer.color.clone();
        };

        let scale = |x: f64, y: f64| ((x + (y - x) * u).round().clamp(0.0, 255.0)) as u8;
        return format!(
            "#{:02x}{:02x}{:02x}",
            scale(ar, br),
            scale(ag, bg),
            scale(ab, bb)
        );
    }

    last.color.clone()
}

const EDGE_PAD_PX: f64 = 8.0;

fn track_position(offset: f64) -> String {
    format!(
        "calc({EDGE_PAD_PX}px + (100% - {:.0}px) * {offset:.4})",
        EDGE_PAD_PX * 2.0
    )
}

fn css_gradient(stops: &[GradientStopSpec]) -> String {
    let mut sorted = stops.iter().collect::<Vec<_>>();
    sorted.sort_by(|a, b| {
        a.offset
            .partial_cmp(&b.offset)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let body = sorted
        .into_iter()
        .map(|stop| format!("{} {}", stop.color, track_position(stop.offset)))
        .collect::<Vec<_>>()
        .join(", ");

    format!("background:linear-gradient(to right, {body})")
}

fn equalized_offset(stops: &[GradientStopSpec], index: usize) -> f64 {
    let left = if index == 0 {
        0.0
    } else {
        stops[index - 1].offset
    };

    let right = if index + 1 < stops.len() {
        stops[index + 1].offset
    } else {
        1.0
    };

    (left + right) / 2.0
}

fn offset_from_pointer(bar: &Option<Element>, client_x: i32) -> Option<f64> {
    let rect = bar.as_ref()?.get_bounding_client_rect();
    let track_width = rect.width() - 2.0 * EDGE_PAD_PX;
    if track_width <= 0.0 {
        return None;
    }

    Some(((client_x as f64 - rect.left() - EDGE_PAD_PX) / track_width).clamp(0.0, 1.0))
}

fn target(event: &web_sys::Event) -> Option<Element> {
    event.target().and_then(|x| x.dyn_into::<Element>().ok())
}

#[component]
pub fn MultiStopGradientSelector(
    stops: Dyn<Vec<GradientStopSpec>>,
    on_change: Rc<dyn Fn(Vec<GradientStopSpec>)>,
    on_reset: Rc<dyn Fn()>,
    is_modified: Dyn<bool>,
    discrete: bool,
    label: String,
) -> View {
    let scope = Scope::current();

    let bar = NodeRef::default();
    let drag = scope.state(None::<(usize, f64)>);
    let current = {
        let stops = stops.clone();
        Rc::new(move || untracked(|| stops.get()))
    };

    let change: Rc<dyn Fn(Vec<GradientStopSpec>)> =
        Rc::new(move |x| on_change(canonicalize_gradient_stops(x)));

    let on_color: Rc<dyn Fn(InputEvent)> = Rc::new({
        let current = current.clone();
        let change = change.clone();
        move |event| {
            let Some(input) = event
                .target()
                .map(|x| x.unchecked_into::<HtmlInputElement>())
            else {
                return;
            };

            let mut next = current();
            if let Some(stop) = event_index(&input).and_then(|x| next.get_mut(x)) {
                stop.color = input.value();
                change(next);
            }
        }
    });

    let on_pointerdown: Rc<dyn Fn(PointerEvent)> = Rc::new({
        let drag = drag.clone();
        let current = current.clone();
        move |event| {
            let Some(target) = target(&event) else {
                return;
            };

            let Some(index) = event_index(&target) else {
                return;
            };

            let Some(offset) = current().get(index).map(|x| x.offset) else {
                return;
            };

            let _ = target.set_pointer_capture(event.pointer_id());
            drag.set(Some((index, offset)));
        }
    });

    let on_pointermove: Rc<dyn Fn(PointerEvent)> = Rc::new({
        let drag = drag.clone();
        let bar = bar.clone();
        move |event| {
            let Some((index, _)) = untracked(|| drag.value()) else {
                return;
            };

            if let Some(offset) =
                offset_from_pointer(&bar.cast::<Element>(), event.client_x() as i32)
            {
                drag.set(Some((index, offset)));
            }
        }
    });

    let on_pointerup: Rc<dyn Fn(PointerEvent)> = Rc::new({
        let drag = drag.clone();
        let bar = bar.clone();
        let current = current.clone();
        let change = change.clone();
        move |event| {
            let Some((index, offset)) = untracked(|| drag.value()) else {
                return;
            };

            let offset = offset_from_pointer(&bar.cast::<Element>(), event.client_x() as i32)
                .unwrap_or(offset);

            drag.set(None);
            let mut next = current();
            let Some(stop) = next.get_mut(index) else {
                return;
            };

            if (stop.offset * 1000.0).round() == (offset * 1000.0).round() {
                return;
            }

            stop.offset = offset;
            change(next);
        }
    });

    let on_grip_dblclick: Rc<dyn Fn(MouseEvent)> = Rc::new({
        let current = current.clone();
        let change = change.clone();
        move |event| {
            event.stop_propagation();
            let mut next = current();
            if let Some(index) = target(&event).and_then(|x| event_index(&x))
                && index < next.len()
            {
                next[index].offset = equalized_offset(&next, index);
                change(next);
            }
        }
    });

    let on_remove: Rc<dyn Fn(MouseEvent)> = Rc::new({
        let current = current.clone();
        let change = change.clone();
        move |event| {
            let mut next = current();
            if let Some(index) = target(&event).and_then(|x| event_index(&x))
                && next.len() > 2
                && index < next.len()
            {
                next.remove(index);
                change(next);
            }
        }
    });

    let on_dblclick = {
        let bar = bar.clone();
        let change = change.clone();
        move |event: MouseEvent| {
            if discrete {
                return;
            }

            let Some(bar) = bar.cast::<Element>() else {
                return;
            };

            if event.target() != Some(bar.clone().unchecked_into()) {
                return;
            }

            let Some(offset) = offset_from_pointer(&Some(bar), event.client_x() as i32) else {
                return;
            };

            let mut next = current();
            next.push(GradientStopSpec {
                color: sample_gradient_hex(&next, offset),
                offset,
            });

            change(next);
        }
    };

    let display = Dyn::new({
        let stops = stops.clone();
        move || {
            let mut stops = stops.get();
            if let Some((index, offset)) = drag.value()
                && let Some(stop) = stops.get_mut(index)
            {
                stop.offset = offset;
            }

            stops
        }
    });

    let can_drag = !discrete;
    let can_remove = { Dyn::new(move || stops.get().len() > 2) };

    let grip = if can_drag {
        "gradient-stop-grip"
    } else {
        "gradient-stop-grip disabled"
    };

    let bar_class = if discrete {
        "gradient-stops-bar discrete"
    } else {
        "gradient-stops-bar"
    };

    let style = display.clone();
    html! {
        <IntlLabel name={label} />
        <div class="color-gradient-container gradient-stops-selector">
            <div
                ref={bar}
                style={css_gradient(&style.get())}
                onclick={on_dblclick.clone()}
                class={bar_class}
            >
                for index in 0..display.get().len() {
                    <div
                        style={display.get().get(index).map(|x| {
                            format!("left:{}", track_position(x.offset))
                        })}
                        class={"gradient-stop-handle"}
                    >
                        <span
                            data-index={index.to_string()}
                            onpointerdown={
                                let on_pointerdown = on_pointerdown.clone();
                                move |event: PointerEvent| {
                                    if can_drag {
                                        on_pointerdown(event)
                                    }
                                }
                            }
                            onpointermove={
                                let on_pointermove = on_pointermove.clone();
                                move |event: PointerEvent| {
                                    if can_drag {
                                        on_pointermove(event)
                                    }
                                }
                            }
                            onpointerup={
                                let on_pointerup = on_pointerup.clone();
                                move |event: PointerEvent| {
                                    if can_drag {
                                        on_pointerup(event)
                                    }
                                }
                            }
                            ondblclick={
                                let on_grip_dblclick = on_grip_dblclick.clone();
                                move |event: MouseEvent| {
                                    if can_drag {
                                        on_grip_dblclick(event)
                                    }
                                }
                            }
                            class={grip}
                        />
                        <span
                            data-index={(!(discrete && !can_remove.get())).then(|| index.to_string())}
                            onclick={
                                let on_remove = on_remove.clone();
                                let can_remove = can_remove.clone();
                                move |event: MouseEvent| {
                                    if untracked(|| can_remove.get()) {
                                        on_remove(event)
                                    }
                                }
                            }
                            class={match (can_remove.get(), discrete) {
                                (true, _) => "gradient-stop-remove",
                                (false, true) => "gradient-stop-lock",
                                (false, false) => "gradient-stop-remove disabled",
                            }}
                        />
                        <input
                            type="color"
                            prop:value={display.get().get(index).map(|x| x.color.clone()).unwrap_or_default()}
                            data-index={index.to_string()}
                            oninput={
                                let on_color = on_color.clone();
                                move |event: InputEvent| on_color(event)
                            }
                            class={"parameter"}
                        />
                    </div>
                }
            </div>
            <ResetButton is_modified={is_modified} on_reset={on_reset.clone()} />
        </div>
    }
}
