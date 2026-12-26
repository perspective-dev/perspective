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
use std::rc::Rc;

use perspective_client::clone;
use perspective_js::utils::global;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::*;

use super::dragdrop::closest_draggable;

const LONG_PRESS_MS: i32 = 500;

const MOVE_TOLERANCE_PX: i32 = 10;

const NATIVE_LONG_PRESS: &str = "a[href], input, textarea, select, [contenteditable=\"true\"]";

const EVENTS: [&str; 6] = [
    "pointerdown",
    "pointermove",
    "pointerup",
    "pointercancel",
    "contextmenu",
    "touchend",
];

struct Timer(i32);

impl Drop for Timer {
    fn drop(&mut self) {
        global::window().clear_timeout_with_handle(self.0);
    }
}

struct Press {
    pointer_id: i32,
    x: i32,
    y: i32,
    target: Element,
    _timer: Timer,
}

impl Press {
    fn is_moved_by(&self, event: &PointerEvent) -> bool {
        (event.client_x() as i32 - self.x).abs() > MOVE_TOLERANCE_PX
            || (event.client_y() as i32 - self.y).abs() > MOVE_TOLERANCE_PX
    }

    fn dispatch_context_menu(&self) -> Result<bool, JsValue> {
        let init = MouseEventInit::new();
        init.set_bubbles(true);
        init.set_cancelable(true);
        init.set_composed(true);
        init.set_client_x(self.x);
        init.set_client_y(self.y);
        let event = MouseEvent::new_with_mouse_event_init_dict("contextmenu", &init)?;
        Ok(!self.target.dispatch_event(&event)?)
    }
}

#[derive(Default)]
enum PressState {
    #[default]
    Idle,

    /// A finger is down and has not moved.
    Pending(Press),

    /// The finger which opened a menu is still down.
    Opened(i32),
}

fn pressed_element(event: &Event) -> Option<Element> {
    let target = event.composed_path().get(0).dyn_into::<Element>().ok()?;
    let is_native = target.closest(NATIVE_LONG_PRESS).ok().flatten().is_some();
    (!is_native && closest_draggable(event).is_none()).then_some(target)
}

fn on_timeout(state: &RefCell<PressState>) {
    let PressState::Pending(press) = state.take() else {
        return;
    };

    if press.dispatch_context_menu().unwrap_or_default() {
        *state.borrow_mut() = PressState::Opened(press.pointer_id);
    }
}

fn on_event(state: &RefCell<PressState>, timeout: &js_sys::Function, event: &Event) {
    let mut state = state.borrow_mut();
    match (event.type_().as_str(), &*state) {
        ("pointerdown", _) => {
            let pointer = event.unchecked_ref::<PointerEvent>();
            if pointer.pointer_type() != "touch" {
                return;
            }

            *state = PressState::Idle;
            if pointer.is_primary()
                && let Some(target) = pressed_element(event)
                && let Ok(handle) = global::window()
                    .set_timeout_with_callback_and_timeout_and_arguments_0(timeout, LONG_PRESS_MS)
            {
                *state = PressState::Pending(Press {
                    pointer_id: pointer.pointer_id(),
                    x: pointer.client_x() as i32,
                    y: pointer.client_y() as i32,
                    target,
                    _timer: Timer(handle),
                });
            }
        },
        ("pointermove", PressState::Pending(press)) => {
            let pointer = event.unchecked_ref::<PointerEvent>();
            if press.pointer_id == pointer.pointer_id() && press.is_moved_by(pointer) {
                *state = PressState::Idle;
            }
        },
        ("pointermove", PressState::Opened(pointer_id)) => {
            if *pointer_id == event.unchecked_ref::<PointerEvent>().pointer_id() {
                event.stop_immediate_propagation();
            }
        },
        ("pointerup" | "pointercancel", PressState::Pending(press)) => {
            if press.pointer_id == event.unchecked_ref::<PointerEvent>().pointer_id() {
                *state = PressState::Idle;
            }
        },
        ("contextmenu", PressState::Pending(_)) => {
            *state = PressState::Idle;
        },
        ("contextmenu", PressState::Opened(_)) if event.is_trusted() => {
            event.prevent_default();
            event.stop_immediate_propagation();
        },
        ("touchend", PressState::Opened(_)) => {
            event.prevent_default();
            *state = PressState::Idle;
        },
        _ => {},
    }
}

/// Dispatches `contextmenu` for a touch held still on `elem`, for platforms
/// which do not dispatch it themselves.
pub struct LongPress {
    elem: HtmlElement,
    on_event: Closure<dyn Fn(Event)>,
    _on_timeout: Closure<dyn Fn()>,
}

impl LongPress {
    pub fn new(elem: &HtmlElement) -> Self {
        let state = Rc::new(RefCell::new(PressState::default()));
        let on_timeout = Closure::<dyn Fn()>::new({
            clone!(state);
            move || on_timeout(&state)
        });

        let timeout = on_timeout
            .as_ref()
            .unchecked_ref::<js_sys::Function>()
            .clone();

        let on_event =
            Closure::<dyn Fn(Event)>::new(move |event: Event| on_event(&state, &timeout, &event));

        let options = AddEventListenerOptions::new();
        options.set_capture(true);
        options.set_passive(false);
        for event in EVENTS {
            let _ = elem.add_event_listener_with_callback_and_add_event_listener_options(
                event,
                on_event.as_ref().unchecked_ref(),
                &options,
            );
        }

        Self {
            elem: elem.clone(),
            on_event,
            _on_timeout: on_timeout,
        }
    }
}

impl Drop for LongPress {
    fn drop(&mut self) {
        for event in EVENTS {
            let _ = self.elem.remove_event_listener_with_callback_and_bool(
                event,
                self.on_event.as_ref().unchecked_ref(),
                true,
            );
        }
    }
}
