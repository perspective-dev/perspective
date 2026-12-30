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

#![doc = include_str!("../README.md")]

extern crate self as perspective_ui;

mod bind;
mod dom;
pub mod event;
mod flow;
mod listen;
mod mount;
mod observer;
mod portal;
mod runtime;
mod scope;
mod sheet;
mod store;
pub mod task;
mod template;
mod view;

/// Derives the getters and setters a [`Store`](struct@Store) has for the fields
/// of a state struct.
///
/// For a struct `Profile`, the derive writes a trait `ProfileStore` and
/// implements it for `Store<Profile>`. The trait has two methods for each
/// field:
///
/// - `name()` gives a clone of the field, and depends on that field only: the
///   caller is told when `name` changes and not when another field does.
/// - `set_name(value)` replaces the store's value with one in which only that
///   field differs.
///
/// The trait is as visible as the struct, and has to be in scope where the
/// methods are called, so a module which uses a `Store<Profile>` imports
/// `ProfileStore` with it.
///
/// # Requirements
///
/// - The struct has named fields, at most 64 of them, and no generic
///   parameters.
/// - The struct and each of its fields are `Clone`.
/// - Each field is `PartialEq`, which is how a change is detected. A field
///   written as an `Rc<_>` is compared by pointer and needs no `PartialEq`.
/// - No field is named `get`, `peek`, `swap`, `update` or `read`, which are
///   methods of [`Store`](struct@Store).
///
/// # Examples
///
/// ```
/// use perspective_ui::{Scope, Store, flush_sync};
///
/// #[derive(Clone, Default, PartialEq, Store)]
/// struct Profile {
///     name: String,
///     visits: u32,
/// }
///
/// let profile = Store::new(Profile::default());
/// let scope = Scope::new();
/// let greeting = scope.memo({
///     let profile = profile.clone();
///     move || format!("Hello, {}", profile.name())
/// });
///
/// profile.set_name("Ada".to_owned());
/// flush_sync();
/// assert_eq!(greeting.get(), "Hello, Ada");
///
/// profile.set_visits(3);
/// assert_eq!(profile.visits(), 3);
/// ```
pub use perspective_ui_macro::Store;
/// Turns a function into a component, which [`html!`] uses as a tag.
///
/// The function's name becomes a type, and each of its arguments becomes a
/// property, which a parent sets with an attribute of the same name. The
/// function returns a [`View`], and runs once for each place the component
/// is used, in a [`Scope`] of its own which is released when the component
/// leaves the page. What changes afterwards is what its template reads.
///
/// # Properties
///
/// - A property is required unless its type is written `Option<T>`. A tag which
///   leaves out a required property does not compile.
/// - A property written `Option<T>` is set with a `T`, and is `None` when it is
///   left out. The component picks its default in its body, with `unwrap_or`
///   and its relatives.
/// - `name?={ option }` in `html!` sets an optional property from an `Option`
///   the parent already holds: `Some` sets it and `None` leaves it out.
/// - A property written [`Dyn<T>`](Dyn) is one the parent may change. It is set
///   with a closure or another `Dyn<T>`, and its `get()` depends on whatever
///   the closure read. Any other property is a plain value, which is fixed when
///   the component is built.
/// - A property named `children` of type [`Children`] takes the content written
///   between the component's tags, which the component places with
///   `{..children}`.
///
/// The function may have generic type parameters, which are inferred from
/// the properties a tag sets.
///
/// # Documentation
///
/// The doc comment of the function becomes the documentation of the
/// component's type, followed by a list of its properties. A doc comment on
/// an argument is shown beside that property in the list. An argument takes
/// no other attribute.
///
/// # Examples
///
/// ```
/// use std::rc::Rc;
///
/// use perspective_ui::{Children, Dyn, View, component, html};
///
/// /// A titled box around its children.
/// #[component]
/// fn Panel(
///     /// Shown above the content.
///     title: Dyn<String>,
///     class: Option<&'static str>,
///     on_close: Option<Rc<dyn Fn()>>,
///     children: Option<Children>,
/// ) -> View {
///     let class = class.unwrap_or("panel");
///     let children = children.unwrap_or_default();
///     let close = on_close.map(|on_close| {
///         html! { <button onclick={move |_| on_close()}>"Close"</button> }
///     });
///
///     html! {
///         <section class={class}>
///             <h2>{ title.get() }</h2>
///             {..close}
///             {..children}
///         </section>
///     }
/// }
///
/// #[component]
/// fn Page(heading: String, on_close: Option<Rc<dyn Fn()>>) -> View {
///     html! {
///         <Panel title={move || heading.clone()} on_close?={on_close}>
///             <p>"Hello"</p>
///         </Panel>
///     }
/// }
/// ```
pub use perspective_ui_macro::component;
/// Builds a [`View`] from markup.
///
/// The markup is compiled to one string of static HTML, which is copied from
/// a `<template>` element each time the view is built, and a list of the
/// positions whose content is computed. A computed position is a Rust
/// expression in braces. When a field of a [`Store`](struct@Store), a [`Memo`]
/// or a [`Dyn`] which the expression read changes, the expression runs again
/// and its position is written, if the value differs from the one shown.
///
/// # Grammar
///
/// | Form | Meaning |
/// | --- | --- |
/// | `"text"` | Static text. |
/// | `{ expr }` | Text computed from `expr`, which is anything that converts into a [`BindValue`]: a string, a number, a `bool`, a `char`, or an `Option` of one. |
/// | `{..expr}` | A [`View`], the [`Children`] of a component, or an `Option` of either, placed here once. |
/// | `name="value"`, `name` | A static attribute. |
/// | `name={ expr }` | A computed attribute. `false` and `None` remove it. |
/// | `{name}` | Short for `name={name}`. |
/// | `prop:value={ expr }` | A property of the element, in place of an attribute. |
/// | `class:active={ expr }` | One class, present while `expr` is `true`. It cannot be combined with a computed `class={ expr }` on the same element. |
/// | `onclick={ handler }` | A listener for a native event, which takes the `web-sys` type of that event. `onclick:once`, `onclick:capture` and `onclick:passive` set the listener's options. |
/// | `on:name={ handler }` | A listener for an event of any name, which takes a [`web_sys::Event`]. |
/// | `ref={ node_ref }` | Puts the element in a [`NodeRef`] while it is on the page. |
/// | `<> .. </>` | A fragment. A template may also have several nodes at its top without one. |
/// | `<Name prop={ expr } />` | A [component](macro@component). `prop?={ option }` sets an optional property from an `Option`. |
///
/// # Blocks
///
/// Content can be chosen and repeated with Rust's own keywords, written
/// between nodes:
///
/// - `if cond { .. } else if cond { .. } else { .. }` and `if let pattern =
///   expr { .. }` show one branch. The content of the block is built again only
///   when the branch taken changes.
/// - `match expr { pattern => { .. } }`, with guards and `|` patterns, shows
///   the content of the arm which matches. The value of `expr` must be
///   `PartialEq + Clone`, and the content is built again when it changes.
/// - `for pattern in expr { .. }` shows its content once for each item. The
///   items must be `Eq + Hash + Clone`. When the list changes, a row whose item
///   is still present is kept and moved, with as few moves as possible, and
///   rows are built for the new items only. [`row_index`] gives a row's
///   position.
///
/// # When expressions run
///
/// A computed text, attribute, property or class may run many times, so it
/// borrows what it uses: clone a value which would be moved out, as in `{
/// name.clone() }`. Handlers, `ref`, `{..expr}` and the properties of a
/// component are evaluated once, when the view is built.
///
/// # Panics
///
/// Panics if no [`Scope`] is entered. A view is built inside a component, or
/// inside the closure given to [`mount`].
///
/// # Examples
///
/// ```
/// use perspective_ui::{Store, View, component, html, row_index};
///
/// #[derive(Clone, Default, PartialEq, Store)]
/// struct Todos {
///     items: Vec<String>,
///     selected: Option<String>,
/// }
///
/// #[component]
/// fn TodoList(todos: Store<Todos>) -> View {
///     html! {
///         if todos.items().is_empty() {
///             <p>"Nothing to do."</p>
///         } else {
///             <ol>
///                 for item in todos.items() {
///                     <li
///                         class:selected={ todos.selected().as_ref() == Some(&item) }
///                         onclick={
///                             let todos = todos.clone();
///                             let item = item.clone();
///                             move |_| todos.set_selected(Some(item.clone()))
///                         }
///                     >
///                         { row_index() + 1 }". "{ item }
///                     </li>
///                 }
///             </ol>
///         }
///     }
/// }
/// ```
pub use perspective_ui_macro::html;
pub use perspective_ui_macro::{html_per_binding, html_selective};
pub use wasm_bindgen;
pub use web_sys;

pub use self::bind::BindValue;
pub use self::flow::{Children, RowIndex, row_index};
pub use self::listen::ListenOptions;
pub use self::mount::{Root, mount};
pub use self::observer::{Memo, Observer};
pub use self::portal::Portal;
pub use self::runtime::{after_commit, batch, flush_sync, flushed, untracked};
pub use self::scope::{Dispatch, Entered, ReducerCx, Scope, State};
pub use self::sheet::Sheet;
pub use self::store::{Fields, Store, Value};
pub use self::view::{Dyn, IntoDyn, IntoView, NodeRef, View, foreign};

/// What the code `html!` and `#[component]` generate calls.
#[doc(hidden)]
pub mod __private {
    pub use crate::bind::Part;
    pub use crate::flow::{Context, Cursor};
    pub use crate::scope::enter_component;
    pub use crate::template::{Instance, Template};

    /// A copy of a block's key, which may be of a `Copy` type.
    pub fn clone<T: Clone>(value: &T) -> T {
        value.clone()
    }
}
