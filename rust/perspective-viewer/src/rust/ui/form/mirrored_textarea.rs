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

//! A `<textarea>` laid over a mirror of its text, so it grows with it.

use std::rc::Rc;

use perspective_ui::{Children, Dyn, NodeRef, View, component, html};
use web_sys::{Event, InputEvent, KeyboardEvent};

#[component]
pub fn MirroredTextarea(
    id: &'static str,
    mirror_id: Option<&'static str>,
    class: Option<Dyn<String>>,
    textarea_ref: Option<NodeRef>,

    mirror_ref: NodeRef,
    placeholder: Option<&'static str>,
    is_empty: Option<Dyn<bool>>,
    disabled: Option<Dyn<bool>>,
    oninput: Option<Rc<dyn Fn(InputEvent)>>,
    onkeydown: Option<Rc<dyn Fn(KeyboardEvent)>>,
    onscroll: Option<Rc<dyn Fn(Event)>>,
    children: Option<Children>,
) -> View {
    let class = class.unwrap_or_default();
    let textarea_ref = textarea_ref.unwrap_or_default();
    let placeholder = placeholder.unwrap_or_default();
    let is_empty = is_empty.unwrap_or_default();
    let disabled = disabled.unwrap_or_default();
    let children = children.unwrap_or_default();

    html! {
        <div
            class={
                let extra = class.get();
                if extra.is_empty() {
                    "mirrored-textarea".to_owned()
                } else {
                    format!("mirrored-textarea {extra}")
                }
            }
        >
            <textarea
                id={id}
                ref={textarea_ref}
                spellcheck={"false"}
                placeholder={placeholder}
                oninput={move |event| {
                    if let Some(oninput) = &oninput {
                        oninput(event);
                    }
                }}
                onkeydown={move |event| {
                    if let Some(onkeydown) = &onkeydown {
                        onkeydown(event);
                    }
                }}
                onscroll={move |event| {
                    if let Some(onscroll) = &onscroll {
                        onscroll(event);
                    }
                }}
                disabled={disabled.get().then_some("disabled")}
                class={"mirrored-textarea-input scrollable"}
            />
            {..children}
            <pre
                id={mirror_id}
                ref={mirror_ref}
                class={if is_empty.get() {
                    "mirrored-textarea-mirror is-empty"
                } else {
                    "mirrored-textarea-mirror"
                }}
            />
        </div>
    }
}

/// Replace the text mirrored by `mirror` with `content`, followed by the space
/// which keeps a trailing line open.
pub fn set_mirror(mirror: &NodeRef, content: &web_sys::Node) {
    if let Some(mirror) = mirror.cast::<web_sys::Element>() {
        let space = perspective_js::utils::global::document().create_text_node(" ");
        mirror.replace_children_with_node_2(content, &space);
    }
}
