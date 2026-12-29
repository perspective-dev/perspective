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

//! Two panes with a mouse-draggable divider which apportions their size.

use std::cell::RefCell;
use std::cmp::max;
use std::rc::Rc;

use perspective_js::utils::{ApiResult, global};
use perspective_ui::{Dyn, NodeRef, Scope, Value, View, after_commit, component, html, untracked};
use wasm_bindgen::JsCast;
use web_sys::{DragEvent, HtmlElement, MouseEvent, PointerEvent};

pub(crate) fn size_style(orientation: Orientation, x: i32) -> String {
    match orientation {
        Orientation::Horizontal => {
            format!("max-width:{x}px;min-width:{x}px;width:{x}px")
        },
        Orientation::Vertical => {
            format!("max-height:{x}px;min-height:{x}px;height:{x}px")
        },
    }
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub enum Orientation {
    #[default]
    Horizontal,
    Vertical,
}

impl Orientation {
    pub(crate) fn client_offset(self, event: &PointerEvent) -> i32 {
        match self {
            Self::Horizontal => event.client_x() as i32,
            Self::Vertical => event.client_y() as i32,
        }
    }
}

pub enum SplitPanelMsg {
    StartResizing(i32, i32, HtmlElement),
    MoveResizing(i32, i32),
    StopResizing(i32),
    Reset,

    /// The size given by the owner of a deferred panel changed.
    Sized(Option<i32>),
}

/// The contents of a split panel, whose element is the caller's.
#[component]
pub fn SplitPanes(
    orientation: Option<Orientation>,
    reverse: Option<bool>,
    deferred: Option<Dyn<bool>>,
    size: Option<Dyn<Option<i32>>>,
    on_reset: Option<Rc<dyn Fn()>>,
    on_resize: Option<Rc<dyn Fn(i32, i32)>>,
    on_resize_finished: Option<Rc<dyn Fn()>>,
    keep: Option<Rc<RefCell<Option<String>>>>,
    first: Rc<dyn Fn() -> View>,
    second: Option<Rc<dyn Fn() -> View>>,
) -> View {
    let orientation = orientation.unwrap_or_default();
    let reverse = reverse.unwrap_or_default();
    let deferred = deferred.unwrap_or_default();
    let size = size.unwrap_or_default();

    let scope = Scope::current();
    let pane = NodeRef::default();
    let resize: RefCell<Option<ResizingState>> = RefCell::default();
    let start = keep
        .as_ref()
        .and_then(|keep| keep.borrow().clone())
        .or_else(|| untracked(|| size.get()).map(|x| size_style(orientation, x)));

    let (style, link) = scope.reducer(Value(start), {
        let pane = pane.clone();
        let deferred = deferred.clone();
        move |style: &Value<Option<String>>, msg, _| match msg {
            SplitPanelMsg::Sized(size) => Value(size.map(|x| size_style(orientation, x))),
            SplitPanelMsg::Reset => {
                if untracked(|| deferred.get()) {
                    if let Some(on_reset) = &on_reset {
                        on_reset();
                    }

                    return style.clone();
                }

                if let Some(on_reset) = on_reset.clone() {
                    after_commit(move || on_reset());
                }

                Value(None)
            },
            SplitPanelMsg::StartResizing(client_offset, pointer_id, pointer_elem) => {
                let released = resize.borrow_mut().take();
                drop(released);
                if let Some(elem) = pane.cast::<HtmlElement>() {
                    *resize.borrow_mut() = ResizingState::new(
                        client_offset,
                        orientation,
                        reverse,
                        &elem,
                        pointer_id,
                        pointer_elem,
                    )
                    .ok();
                }

                style.clone()
            },
            SplitPanelMsg::StopResizing(pointer_id) => {
                let is_resizing = resize
                    .borrow()
                    .as_ref()
                    .is_some_and(|state| state.pointer_id() == pointer_id);

                if is_resizing {
                    let released = resize.borrow_mut().take();
                    drop(released);
                    if let Some(on_resize_finished) = &on_resize_finished {
                        on_resize_finished();
                    }
                }

                style.clone()
            },
            SplitPanelMsg::MoveResizing(pointer_id, client_offset) => {
                let next = resize
                    .borrow()
                    .as_ref()
                    .filter(|state| state.pointer_id() == pointer_id)
                    .map(|state| {
                        (
                            state.get_dimensions(client_offset),
                            state.get_style(client_offset),
                        )
                    });

                match next {
                    Some(((width, height), next)) => {
                        if let Some(on_resize) = &on_resize {
                            on_resize(width, height);
                        }

                        if untracked(|| deferred.get()) {
                            style.clone()
                        } else {
                            Value(next)
                        }
                    },
                    None => style.clone(),
                }
            },
        }
    });

    if let Some(keep) = keep {
        scope.effect({
            let style = style.clone();
            move || *keep.borrow_mut() = style.value()
        });
    }

    let shown = Dyn::new({
        let deferred = deferred.clone();
        let size = size.clone();
        move || {
            if deferred.get() {
                size.get().map(|x| size_style(orientation, x))
            } else {
                style.value()
            }
        }
    });

    scope.effect({
        let link = link.clone();
        move || {
            let size = size.get();
            if deferred.get() {
                let link = link.clone();
                after_commit(move || link.send(SplitPanelMsg::Sized(size)));
            }
        }
    });

    let start = {
        let link = link.clone();
        move |event: PointerEvent| {
            let target = event
                .target()
                .and_then(|x| x.dyn_into::<HtmlElement>().ok());

            if let Some(target) = target {
                link.send(SplitPanelMsg::StartResizing(
                    orientation.client_offset(&event),
                    event.pointer_id(),
                    target,
                ));
            }
        }
    };

    let movement = {
        let link = link.clone();
        move |event: PointerEvent| {
            link.send(SplitPanelMsg::MoveResizing(
                event.pointer_id(),
                orientation.client_offset(&event),
            ))
        }
    };

    let stop = Rc::new({
        let link = link.clone();
        move |event: PointerEvent| link.send(SplitPanelMsg::StopResizing(event.pointer_id()))
    });

    let reset = move |event: MouseEvent| {
        event.prevent_default();
        event.stop_propagation();
        link.send(SplitPanelMsg::Reset);
    };

    let second = second.map(|second| second()).unwrap_or_default();
    html! {
        <div
            ref={pane}
            style={shown.get()}
            class={if shown.get().is_some() {
                "split-panel-child is-width-override"
            } else {
                "split-panel-child"
            }}
        >
            {..first()}
        </div>
        <div
            ondragstart={|event: DragEvent| event.prevent_default()}
            onpointerdown={start}
            onpointermove={movement}
            onpointerup={
                let stop = stop.clone();
                move |event| stop(event)
            }
            onpointercancel={
                let stop = stop.clone();
                move |event| stop(event)
            }
            onlostpointercapture={move |event| stop(event)}
            ondblclick={reset}
            class="split-panel-divider"
        />
        {..second}
    }
}

pub(crate) struct ResizingState {
    cursor: String,
    start: i32,
    total: i32,
    alt: i32,
    orientation: Orientation,
    reverse: bool,
    body_style: web_sys::CssStyleDeclaration,
    pointer_id: i32,
    pointer_elem: HtmlElement,
}

impl Drop for ResizingState {
    fn drop(&mut self) {
        let _ = self.pointer_elem.release_pointer_capture(self.pointer_id);
        let _ = self.body_style.set_property("cursor", &self.cursor);
    }
}

const MINIMUM_SIZE: i32 = 8;

impl ResizingState {
    pub fn new(
        client_offset: i32,
        orientation: Orientation,
        reverse: bool,
        first_elem: &HtmlElement,
        pointer_id: i32,
        pointer_elem: HtmlElement,
    ) -> ApiResult<Self> {
        let total = match orientation {
            Orientation::Horizontal => first_elem.offset_width(),
            Orientation::Vertical => first_elem.offset_height(),
        };

        let alt = match orientation {
            Orientation::Horizontal => first_elem.offset_height(),
            Orientation::Vertical => first_elem.offset_width(),
        };

        pointer_elem.set_pointer_capture(pointer_id)?;
        let body_style = global::body().style();
        let cursor = body_style.get_property_value("cursor")?;
        body_style.set_property("cursor", match orientation {
            Orientation::Horizontal => "col-resize",
            Orientation::Vertical => "row-resize",
        })?;

        Ok(Self {
            cursor,
            start: client_offset,
            orientation,
            reverse,
            total,
            alt,
            body_style,
            pointer_id,
            pointer_elem,
        })
    }

    pub(crate) fn pointer_id(&self) -> i32 {
        self.pointer_id
    }

    fn get_offset(&self, client_offset: i32) -> i32 {
        let delta = if self.reverse {
            self.start - client_offset
        } else {
            client_offset - self.start
        };

        max(MINIMUM_SIZE, self.total + delta)
    }

    pub fn get_style(&self, client_offset: i32) -> Option<String> {
        let offset = self.get_offset(client_offset);
        Some(match self.orientation {
            Orientation::Horizontal => {
                format!("max-width:{offset}px;min-width:{offset}px;width:{offset}px")
            },
            Orientation::Vertical => {
                format!("max-height:{offset}px;min-height:{offset}px;height:{offset}px")
            },
        })
    }

    pub fn get_dimensions(&self, client_offset: i32) -> (i32, i32) {
        let offset = self.get_offset(client_offset);
        match self.orientation {
            Orientation::Horizontal => (std::cmp::max(MINIMUM_SIZE, offset), self.alt),
            Orientation::Vertical => (self.alt, std::cmp::max(MINIMUM_SIZE, offset)),
        }
    }
}
