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

use std::cell::Cell;
use std::rc::Rc;

use perspective_client::clone;
use perspective_js::utils::*;
use perspective_ui::NodeRef;
use wasm_bindgen::prelude::*;
use web_sys::*;

use crate::js::{IntersectionObserver, IntersectionObserverEntry};

pub type DragEndCallback = Closure<dyn FnMut(DragEvent)>;
pub type PointerDownCallback = Closure<dyn FnMut(PointerEvent)>;

pub fn closest_draggable(event: &Event) -> Option<HtmlElement> {
    event
        .composed_path()
        .get(0)
        .dyn_into::<Element>()
        .ok()?
        .closest("[draggable=\"true\"]")
        .ok()
        .flatten()?
        .dyn_into::<HtmlElement>()
        .ok()
}

pub fn clear_document_selection() -> ApiResult<()> {
    if let Some(selection) = global::window().get_selection()?
        && !selection.is_collapsed()
    {
        selection.remove_all_ranges()?;
    }

    Ok(())
}

pub struct DragTargetState {
    target: HtmlElement,
    shadow_root: ShadowRoot,
    alive: Rc<Cell<bool>>,
    observer: IntersectionObserver,
}

impl DragTargetState {
    pub fn new(host: HtmlElement, target: HtmlElement) -> Self {
        let shadow_root = host.shadow_root().unwrap();
        let alive = Rc::new(Cell::new(true));
        let observer = IntersectionObserver::new(
            &Closure::<dyn FnMut(js_sys::Array)>::new({
                clone!(target, shadow_root, alive);
                move |records: js_sys::Array| {
                    if !alive.get() {
                        return;
                    }

                    for record in records.iter() {
                        let record: IntersectionObserverEntry = record.unchecked_into();
                        if !record.is_intersecting() {
                            let _ = shadow_root.append_child(&target);
                            return;
                        }
                    }
                }
            })
            .into_js_value()
            .unchecked_into(),
        );

        observer.observe(target.as_ref());
        Self {
            target,
            shadow_root,
            alive,
            observer,
        }
    }
}

impl Drop for DragTargetState {
    fn drop(&mut self) {
        self.alive.set(false);
        self.observer.unobserve(&self.target);
        if self.target.is_connected() {
            let _ = self.shadow_root.remove_child(&self.target);
        }
    }
}

/// Safari has no `relatedTarget` on `dragleave`, so the zone's `dragenter`
/// records that the next leave is from a child.
pub fn rearm_safari_flag(event: &DragEvent, zone: &NodeRef) {
    if event.related_target().is_none()
        && let Some(elem) = zone.cast::<HtmlElement>()
    {
        let _ = elem.dataset().set("safaridragleave", "true");
    }
}

pub fn drag_enter(
    zone: &NodeRef,
    callback: impl Fn() + Clone + 'static,
) -> impl Fn(DragEvent) + Clone + 'static {
    let zone = zone.clone();
    move |event: DragEvent| {
        event.stop_propagation();
        event.prevent_default();
        rearm_safari_flag(&event, &zone);
        callback();
    }
}

pub fn drag_leave(
    zone: &NodeRef,
    callback: impl Fn() + Clone + 'static,
) -> impl Fn(DragEvent) + Clone + 'static {
    let zone = zone.clone();
    move |event: DragEvent| {
        let result = (|| -> ApiResult<()> {
            event.stop_propagation();
            event.prevent_default();
            let mut related = event
                .related_target()
                .or_else(|| Some(JsValue::UNDEFINED.unchecked_into::<EventTarget>()))
                .and_then(|x| x.dyn_into::<Element>().ok());

            if related
                .as_ref()
                .is_some_and(|x| x.has_attribute("aria-hidden"))
            {
                related = Some(
                    related
                        .into_apierror()?
                        .parent_node()
                        .into_apierror()?
                        .dyn_ref::<ShadowRoot>()
                        .ok_or_else(|| JsValue::from("Chrome drag/drop bug detection failed"))?
                        .host()
                        .unchecked_into::<Element>(),
                )
            }

            let current = zone.cast::<HtmlElement>().into_apierror()?;
            match related {
                Some(ref related) => {
                    if !current.contains(Some(related)) && related.parent_element().is_some() {
                        callback();
                    }
                },
                None => {
                    let dataset = current.dataset();
                    if dataset.get("safaridragleave").is_some() {
                        dataset.delete("safaridragleave");
                    } else {
                        callback();
                    }
                },
            };

            Ok(())
        })();

        if let Err(e) = result {
            web_sys::console::warn_1(&e.into());
        }
    }
}
