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

use wasm_bindgen::{JsCast, UnwrapThrowExt};
use web_sys::Node;

use crate::dom;

/// The nodes a template or a component produced, not yet in the page.
pub struct View {
    pub(crate) node: Node,
    pub(crate) edges: u8,
}

impl Default for View {
    fn default() -> Self {
        Self {
            node: dom::fragment(),
            edges: 0,
        }
    }
}

impl View {
    /// The node which holds this view's content until it is inserted.
    pub fn node(&self) -> &Node {
        &self.node
    }
}

/// A view of `node`, which was made elsewhere and which is put in place, and
/// leaves the page with the content around it, without being changed.
///
/// # Examples
///
/// ```
/// use perspective_ui::{View, component, foreign, html};
/// use web_sys::Element;
///
/// #[component]
/// fn Figure(canvas: Element, caption: String) -> View {
///     html! {
///         <figure>
///             {..foreign(&canvas)}
///             <figcaption>{ caption.clone() }</figcaption>
///         </figure>
///     }
/// }
/// ```
pub fn foreign(node: &Node) -> View {
    let view = View::default();
    view.node.append_child(node).unwrap_throw();
    view
}

/// What a `{..expr}` position of a template accepts.
pub trait IntoView {
    fn into_view(self) -> View;
}

impl IntoView for View {
    fn into_view(self) -> View {
        self
    }
}

impl<T: IntoView> IntoView for Option<T> {
    fn into_view(self) -> View {
        self.map(IntoView::into_view).unwrap_or_default()
    }
}

/// A slot which holds the element a `ref` attribute was written on, while
/// that element's scope is alive.
#[derive(Clone, Default)]
pub struct NodeRef(Rc<RefCell<Option<Node>>>);

impl PartialEq for NodeRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl NodeRef {
    pub fn get(&self) -> Option<Node> {
        self.0.borrow().clone()
    }

    /// The node as a `T`, without checking that it is one.
    pub fn cast<T: JsCast>(&self) -> Option<T> {
        self.get().map(JsCast::unchecked_into)
    }

    pub(crate) fn set(&self, node: Option<Node>) {
        *self.0.borrow_mut() = node;
    }
}

/// A component property which the parent computes and may change.
///
/// A `Dyn<T>` holds a closure. Reading it with [`Dyn::get`] inside a
/// template, a memo or an effect depends on whatever the closure read, so
/// the reader runs again when the parent's state changes. A property of any
/// other type is a plain value, which is fixed when the component is built.
///
/// # Examples
///
/// ```
/// use perspective_ui::{Dyn, State, View, component, html};
///
/// #[component]
/// fn Label(text: Dyn<String>) -> View {
///     html! { <label>{ text.get() }</label> }
/// }
///
/// #[component]
/// fn Form(name: State<String>) -> View {
///     html! {
///         <Label text={move || format!("Name: {}", name.value())} />
///         <Label text={Dyn::constant("Required".to_owned())} />
///     }
/// }
/// ```
pub struct Dyn<T>(Rc<dyn Fn() -> T>);

impl<T> Clone for Dyn<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: Default + 'static> Default for Dyn<T> {
    fn default() -> Self {
        Self(Rc::new(T::default))
    }
}

impl<T: 'static> Dyn<T> {
    /// A property computed by `f`, each time it is read.
    pub fn new(f: impl Fn() -> T + 'static) -> Self {
        Self(Rc::new(f))
    }

    /// A property whose value never changes.
    pub fn constant(value: T) -> Self
    where
        T: Clone,
    {
        Self(Rc::new(move || value.clone()))
    }

    /// The current value, read as a dependency on whatever it is computed
    /// from.
    pub fn get(&self) -> T {
        (self.0)()
    }
}

/// What a `Dyn<T>` property accepts: a closure, or another `Dyn<T>`.
pub trait IntoDyn<T> {
    fn into_dyn(self) -> Dyn<T>;
}

impl<T, F: Fn() -> T + 'static> IntoDyn<T> for F {
    fn into_dyn(self) -> Dyn<T> {
        Dyn(Rc::new(self))
    }
}

impl<T> IntoDyn<T> for Dyn<T> {
    fn into_dyn(self) -> Dyn<T> {
        self
    }
}
