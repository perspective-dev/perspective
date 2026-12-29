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

//! A modal (menu / completion dropdown) anchored to a `target` element, hosted
//! as a light-DOM child of the `<perspective-viewer>` in the top layer.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use perspective_js::utils::global;
use perspective_ui::task::Abort;
use perspective_ui::{
    Children, Dyn, ListenOptions, NodeRef, Portal, Scope, Sheet, Store, Value, View, after_commit,
    component, html, untracked,
};
use web_sys::{CustomEvent, Event, FocusEvent, HtmlElement, KeyboardEvent, PointerEvent};

use crate::ui::portal::{MODAL_SLOT, is_same_node, is_user_scroll, nearest_viewer};
use crate::utils::*;

const HOST_STYLE: &str = "position: fixed; right: auto; bottom: auto; margin: 0px;";

const HOST_ATTRIBUTES: &[(&str, &str)] = &[("slot", MODAL_SLOT), ("style", HOST_STYLE)];

pub enum PortalModalMsg {
    Reposition,
}

/// Shows its children in a modal while `target` is some element.
#[component]
pub fn Modal(
    tag: &'static str,
    sheet: &'static Sheet,
    target: Dyn<Option<HtmlElement>>,
    own_focus: Option<bool>,
    on_close: Option<Rc<dyn Fn()>>,
    mount: Option<HtmlElement>,
    follow: Option<Dyn<()>>,
    flipped: Option<Store<Value<bool>>>,
    children: Option<Children>,
) -> View {
    let own_focus = own_focus.unwrap_or(true);
    let on_close = on_close.unwrap_or_else(no_op);
    let follow = follow.unwrap_or_default();
    let children = children.unwrap_or_default();

    html! {
        if target.get().is_some() {
            <ModalOpen
                tag={tag}
                sheet={sheet}
                target={target.clone()}
                own_focus={own_focus}
                on_close={on_close.clone()}
                mount?={mount.clone()}
                follow={follow.clone()}
                flipped?={flipped.clone()}
            >
                {..children.clone()}
            </ModalOpen>
        }
    }
}

fn no_op() -> Rc<dyn Fn()> {
    Rc::new(|| {})
}

fn position(
    host: &HtmlElement,
    target: &HtmlElement,
    visible: bool,
    flipped: Option<&Store<Value<bool>>>,
) {
    let anchor = Bounds::from(&target.get_bounding_client_rect());
    if visible {
        let placement = apply_placement(host, &anchor, ModalSide::Below);
        if let Some(flipped) = flipped {
            flipped.set(placement.flipped_vertical);
        }
    } else {
        let style = host.style();
        let _ = style.set_property("top", &format!("{}px", anchor.bottom - 1.0));
        let _ = style.set_property("left", &format!("{}px", anchor.left));
    }
}

#[component]
fn ModalOpen(
    tag: &'static str,
    sheet: &'static Sheet,
    target: Dyn<Option<HtmlElement>>,
    own_focus: bool,
    on_close: Rc<dyn Fn()>,
    mount: Option<HtmlElement>,
    follow: Dyn<()>,
    flipped: Option<Store<Value<bool>>>,
    children: Children,
) -> View {
    let scope = Scope::current();
    let initial = untracked(|| target.get()).expect("an open modal has a target");
    let (visible, link) = scope.reducer(Value(false), |_: &Value<bool>, msg, _| match msg {
        PortalModalMsg::Reposition => Value(true),
    });
    let current = Rc::new(RefCell::new(initial.clone()));
    let parent = mount
        .or_else(|| nearest_viewer(&initial))
        .unwrap_or_else(|| {
            tracing::warn!(
                "`{tag}` target is outside any <perspective-viewer>; mounting on <body> unthemed"
            );

            global::body()
        });

    let host_ref = NodeRef::default();
    let parent_node: web_sys::Node = parent.into();
    let shown = visible.clone();
    let content = html! {
        <Portal
            mount={parent_node}
            sheet={sheet}
            tag={tag}
            host={host_ref.clone()}
            attributes={HOST_ATTRIBUTES}
        >
            <style prop:textContent={if shown.value() { "" } else { ":host{opacity:0}" }} />
            {..children.clone()}
        </Portal>
    };

    let Some(host) = host_ref.cast::<HtmlElement>() else {
        return content;
    };

    let close: Rc<dyn Fn()> = Rc::new({
        clone!(initial);
        move || {
            let _ = initial.class_list().remove_1("modal-target");
            on_close();
        }
    });

    let reposition: Rc<dyn Fn()> = Rc::new({
        clone!(host, current, flipped);
        move || {
            let target = current.borrow().clone();
            position(&host, &target, true, flipped.as_ref());
            link.send(PortalModalMsg::Reposition);
            if own_focus {
                let _ = host.focus();
            }
        }
    });

    let on_shift: Rc<dyn Fn()> = if own_focus {
        close.clone()
    } else {
        reposition.clone()
    };

    position(&host, &initial, false, flipped.as_ref());
    let _ = initial.class_list().add_1("modal-target");
    let capture = ListenOptions {
        capture: true,
        ..ListenOptions::default()
    };

    let window = global::window();
    let is_outside_scroll = {
        clone!(host, initial);
        move |event: &Event| {
            !is_same_node(event, &host) && !is_same_node(event, &initial) && is_user_scroll(event)
        }
    };

    let on_scroll = Rc::new({
        clone!(on_shift);
        move |event: Event| {
            if is_outside_scroll(&event) {
                on_shift();
            }
        }
    });

    scope.listen_on(&window, "scroll", capture, {
        clone!(on_scroll);
        move |event: Event| on_scroll(event)
    });

    scope.listen_on(&window, "wheel", capture, {
        clone!(close, host);
        move |event: Event| {
            if !event.composed_path().includes(host.as_ref(), 0) {
                close();
            }
        }
    });

    scope.listen_on(&window, "resize", ListenOptions::default(), {
        clone!(on_shift);
        move |_: Event| on_shift()
    });

    if let Some(root) = host
        .parent_element()
        .and_then(|viewer| viewer.shadow_root())
    {
        scope.listen_on(&root, "scroll", capture, move |event: Event| {
            on_scroll(event)
        });
    }

    if own_focus {
        let _ = host.set_attribute("tabindex", "0");
        let document = global::document();
        scope.listen_on(&document, "pointerdown", capture, {
            clone!(close, host, initial);
            move |event: PointerEvent| {
                let path = event.composed_path();
                if !path.includes(host.as_ref(), 0) && !path.includes(initial.as_ref(), 0) {
                    close();
                }
            }
        });

        scope.listen_on(&document, "keydown", capture, {
            clone!(close);
            move |event: KeyboardEvent| {
                if event.key() == "Escape" {
                    close();
                }
            }
        });

        scope.listen_on(&host, "blur", ListenOptions::default(), {
            clone!(close);
            move |_: FocusEvent| close()
        });

        let _ = host.focus();
    }

    scope.spawn(
        Abort::AtCheckpoint,
        |_| async {
            request_animation_frame().await;
        },
        {
            clone!(reposition);
            move |()| reposition()
        },
    );

    let is_first = Cell::new(true);
    scope.effect({
        clone!(target, current, visible, host);
        move || {
            follow.get();
            let next = target.get();
            if is_first.replace(false) {
                return;
            }

            let Some(next) = next else { return };
            let previous = current.replace(next.clone());
            if previous != next {
                let _ = previous.class_list().remove_1("modal-target");
            }

            clone!(host, flipped, visible);
            after_commit(move || {
                if untracked(|| visible.value()) {
                    position(&host, &next, true, flipped.as_ref());
                    if own_focus {
                        let _ = host.focus();
                    }
                }
            });
        }
    });

    scope.on_cleanup({
        clone!(current);
        move || {
            let current = current.borrow();
            let _ = current.class_list().remove_1("modal-target");
            if untracked(|| target.get()).is_some()
                && let Ok(event) = CustomEvent::new("-perspective-close-expression")
            {
                let _ = current.dispatch_event(&event);
            }
        }
    });

    content
}
