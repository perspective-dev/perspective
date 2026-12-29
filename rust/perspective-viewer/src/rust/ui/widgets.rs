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

//! Small shared widgets: labels, buttons, disclosure groups and error
//! messages.

use std::rc::Rc;

use perspective_js::utils::ApiFuture;
use perspective_ui::{Children, Dyn, NodeRef, Scope, View, component, html};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Element, Event, MouseEvent};

use crate::js::{MimeType, copy_to_clipboard};
use crate::queries::StatusError;
use crate::ui::form::intl_label::{intl_content_style, intl_slug};

/// A `<label>` whose text is the intl string for a schema key.
#[component]
pub fn IntlLabel(name: String, group: Option<bool>, class: Option<&'static str>) -> View {
    let group = group.unwrap_or_default();
    let class = class.unwrap_or_default();

    let slug = intl_slug(&name);
    let (id, var) = if group {
        (format!("{name}-group-label"), format!("group-{slug}"))
    } else {
        (format!("{name}-label"), slug)
    };

    let style = intl_content_style(&var);
    let class = if class.is_empty() {
        "intl-label".to_owned()
    } else {
        format!("intl-label {class}")
    };

    html! { <label id={id.clone()} style={style.clone()} class={class.clone()} /> }
}

#[component]
pub fn SidebarCloseButton(id: String, on_close_sidebar: Rc<dyn Fn()>) -> View {
    html! {
        <div onclick={move |_| on_close_sidebar()} id={id.clone()} class={"sidebar_close_button"}>
            <div class="sidebar_close_button_inner">
                <span class="icon" />
            </div>
        </div>
    }
}

fn toggle_all(event: &MouseEvent) {
    if !event.shift_key() {
        return;
    }

    event.prevent_default();
    let Some(details) = event
        .target()
        .and_then(|x| x.dyn_into::<Element>().ok())
        .and_then(|x| x.closest("details.control-group").ok().flatten())
    else {
        return;
    };

    let Some(scope) = details
        .closest(".tab-section")
        .ok()
        .flatten()
        .or_else(|| details.parent_element())
    else {
        return;
    };

    let expand = !details.has_attribute("open");
    let Ok(groups) = scope.query_selector_all("details.control-group") else {
        return;
    };

    for i in 0..groups.length() {
        let Some(el) = groups.item(i).and_then(|x| x.dyn_into::<Element>().ok()) else {
            continue;
        };

        if expand {
            let _ = el.set_attribute("open", "");
        } else {
            let _ = el.remove_attribute("open");
        }
    }
}

/// A collapsible group of controls, which `open` only starts open or closed.
#[component]
pub fn ControlGroup(
    group_key: String,
    open: bool,
    on_toggle: Option<Rc<dyn Fn(String, bool)>>,
    summary: Option<Rc<dyn Fn() -> View>>,
    class: Option<Dyn<String>>,
    children: Option<Children>,
) -> View {
    let class = class.unwrap_or_default();
    let children = children.unwrap_or_default();

    let details = NodeRef::default();
    let emit: Rc<dyn Fn()> = Rc::new({
        let details = details.clone();
        let group_key = group_key.clone();
        move || {
            if let Some(on_toggle) = &on_toggle
                && let Some(el) = details.cast::<Element>()
            {
                on_toggle(group_key.clone(), el.has_attribute("open"));
            }
        }
    });

    let class = move || match class.get() {
        x if x.is_empty() => "control-group".to_owned(),
        x => format!("control-group {x}"),
    };

    let summary = match summary {
        Some(summary) => summary(),
        None => {
            let name = group_key;
            html! { <IntlLabel name={name} group={true} /> }
        },
    };

    let view = {
        let emit = emit.clone();
        html! {
            <details
                ref={details}
                ontoggle={move |_: Event| emit()}
                open={open.then_some("open")}
                class={class()}
            >
                <summary onclick={|event: MouseEvent| toggle_all(&event)}>
                    <span class="control-group-chevron shift-alt-icon" />
                    {..summary}
                </summary>
                {..children}
            </details>
        }
    };

    Scope::current().on_cleanup(move || emit());
    view
}

fn copy_text(text: String) {
    ApiFuture::spawn(copy_to_clipboard(
        async move {
            let options = web_sys::BlobPropertyBag::new();
            options.set_type("text/plain");
            let parts = js_sys::Array::of1(&JsValue::from(text));
            Ok(web_sys::Blob::new_with_str_sequence_and_options(
                &parts, &options,
            )?)
        },
        MimeType::TextPlain,
    ));
}

/// An error's message, with its stack behind a collapsed details toggle.
#[component]
pub fn ErrorDialog(
    error: StatusError,
    on_reconnect: Option<Rc<dyn Fn()>>,
    id: Option<String>,
    class: Option<&'static str>,
) -> View {
    let class = class.unwrap_or_default();

    let class = if class.is_empty() {
        "error-dialog scrollable".to_owned()
    } else {
        format!("error-dialog scrollable {class}")
    };

    let text = format!("{} {}\n{}", error.kind, error.message, error.stack);
    let message = format!("{} {}", error.kind, error.message);
    let stack = error.stack;
    html! {
        <div id={id.clone()} class={class.clone()}>
            <div class="error-dialog-message">{ message.clone() }</div>
            <details class="error-dialog-details">
                <summary>
                    <span style={intl_content_style("error-details")} class={"ws-label"} />
                    if on_reconnect.is_some() {
                        <button
                            class={"error-dialog-reconnect ws-label"}
                            style={intl_content_style("client-reconnect")}
                            onclick={
                                let on_reconnect = on_reconnect.clone();
                                move |event: MouseEvent| {
                                    event.prevent_default();
                                    if let Some(on_reconnect) = &on_reconnect {
                                        on_reconnect();
                                    }
                                }
                            }
                        />
                    }
                    <button
                        class={"error-dialog-copy ws-label"}
                        style={intl_content_style("copy-button")}
                        onclick={move |event: MouseEvent| {
                            event.prevent_default();
                            copy_text(text.clone());
                        }}
                    />
                </summary>
                <div class="error-dialog-stack scrollable">{ stack.clone() }</div>
            </details>
        </div>
    }
}
