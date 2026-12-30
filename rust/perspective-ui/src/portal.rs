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

use wasm_bindgen::{JsValue, UnwrapThrowExt};
use web_sys::Node;

use crate::flow::Children;
use crate::sheet::Sheet;
use crate::view::{NodeRef, View};
use crate::{component, dom, scope};

/// Shows its children in the top layer of the page, in a shadow root on a
/// `tag` element which is appended to `mount` once they are built.
///
/// The host element is a manual popover, so its content is drawn above the
/// rest of the page wherever `mount` is, and it is hidden and removed when
/// the portal's scope is released. The children are built in the scope of
/// the component which wrote them, and read its state as any other content
/// does.
///
/// # Examples
///
/// ```
/// use perspective_ui::{Portal, Sheet, View, component, html};
/// use web_sys::Node;
///
/// static MENU: Sheet = Sheet::new("menu { display: block; }");
///
/// #[component]
/// fn Menu(body: Node, items: Vec<String>) -> View {
///     html! {
///         <Portal mount={body} sheet={&MENU} tag="app-menu">
///             <menu>
///                 for item in items.clone() {
///                     <li>{ item }</li>
///                 }
///             </menu>
///         </Portal>
///     }
/// }
/// ```
#[component]
pub fn Portal(
    /// The node the host element is appended to.
    mount: Node,
    /// The stylesheet the portal's shadow root adopts.
    sheet: &'static Sheet,
    /// The tag of the host element, which is `div` when left out.
    tag: Option<&'static str>,
    /// Holds the host element while the portal is shown.
    host: Option<NodeRef>,
    /// Attributes set on the host element when it is made.
    attributes: Option<&'static [(&'static str, &'static str)]>,
    /// The content shown in the shadow root.
    children: Option<Children>,
) -> View {
    let tag = tag.unwrap_or("div");
    let host = host.unwrap_or_default();
    let attributes = attributes.unwrap_or_default();
    let children = children.unwrap_or_default();

    let scope = scope::current();
    let none = JsValue::UNDEFINED;
    let registry = scope.registry();
    let registry = registry.as_deref().unwrap_or(&none);
    let element = dom::portal(tag, registry, &sheet.object());
    for (name, value) in attributes {
        let _ = element.set_attribute(name, value);
    }

    host.set(Some(element.clone().into()));
    scope.on_cleanup(Box::new({
        let element = element.clone();
        move || {
            host.set(None);
            let _ = element.hide_popover();
            element.remove();
        }
    }));

    let root = element.shadow_root().unwrap_throw();
    root.append_child(&children.build().node).unwrap_throw();
    mount.append_child(&element).unwrap_throw();
    let _ = element.show_popover();
    View::default()
}
