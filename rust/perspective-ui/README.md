# perspective-ui

A tiny UI framework for Rust and WebAssembly, inspired by
[Lit](https://lit.dev/).

`perspective-ui` was written for the
[Perspective](https://github.com/perspective-dev/perspective) viewer, but it
does not depend on Perspective and can be used on its own.

- **Compiled templates.** `html!` turns markup into one static HTML string,
  cloned from a `<template>` element, plus a list of the positions that change.
  There is no virtual DOM and no diffing of markup.
- **Field-level change tracking.** A `Store` holds one immutable struct.
  Replacing it tells each reader which of the fields it read have changed, so a
  template only recomputes the positions that depend on those fields.
- **Scopes own everything.** State, effects, listeners and tasks belong to the
  scope of the component that made them, and are released together when it
  leaves the page.
- **Ordered updates.** Writes are collected and applied in one flush: memos
  first, then template positions and effects, then callbacks that read layout.
- **Shadow DOM first.** Stylesheets are constructed once and adopted by the
  document or shadow root that needs them, and scoped custom element registries
  are respected.

## Install

```toml
[dependencies]
perspective-ui = "5"
wasm-bindgen = "0.2"
web-sys = { version = "0.3", features = ["Document", "HtmlElement", "Window"] }
```

Build it like any other `wasm-bindgen` crate. The crate carries one small
JavaScript module as a `wasm-bindgen` snippet, so use the `web` or `bundler`
target rather than `no-modules`.

## Quick start

```rust
use perspective_ui::{Scope, View, component, mount, html};
use wasm_bindgen::prelude::*;
use web_sys::MouseEvent;

#[component]
fn Counter(start: Option<u32>) -> View {
    let count = Scope::current().state(start.unwrap_or(0));
    let increment = {
        let count = count.clone();
        move |_: MouseEvent| count.set(count.value() + 1)
    };

    html! {
        <button onclick={increment}>"Clicked "{ count.value() }" times"</button>
    }
}

#[wasm_bindgen(start)]
fn start() {
    let body = web_sys::window().unwrap().document().unwrap().body().unwrap();
    let root = mount(&body, || html! { <Counter start={10} /> });
    std::mem::forget(root);
}
```

`mount` returns a `Root`. Dropping it removes the view from the page and
releases everything the view owns, so keep it for as long as the view should
stay.

## State

A `Store<S>` holds a value of a struct `S`. `#[derive(Store)]` gives the store
one getter and one setter for each field.

```rust
use perspective_ui::{Store, View, component, html};

#[derive(Clone, Default, PartialEq, Store)]
struct Profile {
    name: String,
    visits: u32,
}

#[component]
fn ProfileCard(profile: Store<Profile>) -> View {
    html! {
        <h1>{ profile.name() }</h1>
        <p>"Visits: "{ profile.visits() }</p>
    }
}

fn visit(profile: &Store<Profile>) {
    profile.set_visits(profile.visits() + 1);
}
```

Calling `visit` rewrites the text of the `<p>` and leaves the `<h1>` alone,
because only `visits` differs.

- `store.name()` reads one field and depends on that field only. `store.get()`
  reads the whole value and depends on every field.
- `store.set_name(..)` replaces one field. `store.swap(..)` and
  `store.update(..)` replace the value, and only the fields that compare as
  different are reported as changed.
- Fields are compared with `==`, except a field written as an `Rc<_>`, which is
  compared by pointer.
- `Value<T>` is a one-field store for a single value, and `State<T>` is the name
  for `Store<Value<T>>`. Read it with `value()` and write it with `set(..)`.
- `Memo<T>` is a value computed from stores. It is recomputed when a field it
  read changes, and its own readers are told only when the result differs.
- `batch(|| ..)` holds back every write made inside it and applies them
  together. `untracked(|| ..)` reads stores without depending on them.

## Templates

`html!` accepts markup close to HTML. Text is written in quotes, and Rust
expressions go in braces.

| Form                               | Meaning                                                                                                                        |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| `"text"`                           | Static text.                                                                                                                   |
| `{ expr }`                         | Text computed from `expr`: a string, number, `bool`, `char` or an `Option` of one.                                             |
| `{..expr}`                         | A `View`, the `Children` of a component, or an `Option` of either.                                                             |
| `name="value"`, `name`             | A static attribute.                                                                                                            |
| `name={ expr }`                    | A computed attribute.                                                                                                          |
| `{name}`                           | Short for `name={name}`.                                                                                                       |
| `prop:value={ expr }`              | A property of the element, not an attribute.                                                                                   |
| `class:active={ expr }`            | One class, present while `expr` is `true`.                                                                                     |
| `onclick={ handler }`              | A listener, which takes the `web-sys` type of the event. `onclick:once`, `:capture` and `:passive` set the listener's options. |
| `on:name={ handler }`              | A listener for an event with any name, which takes a `web_sys::Event`.                                                         |
| `ref={ node_ref }`                 | Puts the element in a `NodeRef` while it's on the page.                                                                        |
| `if`, `else if`, `else`, `if let`  | Content that is shown conditionally.                                                                                           |
| `match expr { pattern => { .. } }` | One of several pieces of content.                                                                                              |
| `for pattern in expr { .. }`       | One piece of content for each item.                                                                                            |
| `<> .. </>`                        | A fragment, for a template with several nodes.                                                                                 |

```rust
use perspective_ui::{Store, View, component, row_index, html};

#[derive(Clone, Default, PartialEq, Store)]
struct Todos {
    items: Vec<String>,
    selected: Option<String>,
}

#[component]
fn TodoList(todos: Store<Todos>) -> View {
    html! {
        if todos.items().is_empty() {
            <p>"Nothing to do."</p>
        } else {
            <ol>
                for item in todos.items() {
                    <li
                        class:selected={ todos.selected().as_ref() == Some(&item) }
                        onclick={
                            let todos = todos.clone();
                            let item = item.clone();
                            move |_| todos.set_selected(Some(item.clone()))
                        }
                    >
                        { row_index() + 1 }". "{ item }
                    </li>
                }
            </ol>
        }
    }
}
```

The condition of an `if` and the value a `match` reads must be
`PartialEq + Clone`. The content of the block is built again only when the
branch taken changes.

The items of a `for` block must be `Eq + Hash + Clone`. When the list changes, a
row whose item is still present is kept and moved, with as few moves as
possible, and only the rows for new items are built.

## Components

`#[component]` turns a function into a component.

```rust
use std::rc::Rc;

use perspective_ui::{Children, Dyn, View, component, html};

#[component]
fn Panel(
    title: Dyn<String>,
    class: Option<&'static str>,
    on_close: Option<Rc<dyn Fn()>>,
    children: Option<Children>,
) -> View {
    let class = class.unwrap_or("panel");
    let children = children.unwrap_or_default();
    let close = on_close.map(|on_close| {
        html! { <button onclick={move |_| on_close()}>"Close"</button> }
    });

    html! {
        <section class={class}>
            <h2>{ title.get() }</h2>
            {..close}
            {..children}
        </section>
    }
}

#[component]
fn Page(heading: String, on_close: Option<Rc<dyn Fn()>>) -> View {
    html! {
        <Panel title={move || heading.clone()} on_close?={on_close}>
            <p>"Hello"</p>
        </Panel>
    }
}
```

- A property is required unless its type is written `Option<T>`.
- An `Option<T>` property is set with a `T`, and is `None` when left out.
- `name?={ option }` passes an `Option` the caller already holds: `Some` sets
  the property and `None` omits it.
- A `Dyn<T>` property is one the parent may change. It is set with a closure or
  another `Dyn<T>`. Every other property is a plain value, fixed when the
  component is created.
- A `children` property of type `Children` receives the content between the
  component's tags. The component decides where it goes with `{..children}`.
- A component's function runs once.

## Scopes

`Scope::current()` is the scope of the component being built. What it creates
lives until that component leaves the page.

| Method                                      | Use                                                                        |
| ------------------------------------------- | -------------------------------------------------------------------------- |
| `state(value)`                              | A `State<T>` local to the component.                                       |
| `memo(\|\| ..)`                             | A `Memo<T>`.                                                               |
| `effect(\|\| ..)`                           | Runs now, and again after a field it read changes.                         |
| `reducer(model, reduce)`                    | A store that changes only through actions, with a `Dispatch` to send them. |
| `listen_on(target, name, options, handler)` | A listener on a node outside the template, such as the window.             |
| `spawn(abort, task, on_done)`               | Runs a future, and drops its result if the scope is gone by then.          |
| `on_cleanup(\|\| ..)`                       | Runs when the scope is released.                                           |

```rust
use perspective_ui::{Scope, Store, Value, View, component, html};

enum Action {
    Add(u32),
    Reset,
}

#[component]
fn Tally(step: u32) -> View {
    let scope = Scope::current();
    let (total, dispatch) = scope.reducer(Value(0u32), |total, action, _| match action {
        Action::Add(n) => Value(total.0 + n),
        Action::Reset => Value(0),
    });

    let is_large = scope.memo({
        let total: Store<Value<u32>> = total.clone();
        move || total.value() > 100
    });

    let add = {
        let dispatch = dispatch.clone();
        move |_| dispatch.send(Action::Add(step))
    };

    html! {
        <output class:large={ is_large.get() }>{ total.value() }</output>
        <button onclick={add}>"Add"</button>
        <button onclick={move |_| dispatch.send(Action::Reset)}>"Reset"</button>
    }
}
```

Two modules hold the rest. `event` has `Event`, for synchronous notifications
between parts of a program. `task` has what `spawn` takes, and `Queue`, `Latest`
and `Ledger` for ordering asynchronous work.

## When updates happen

A write to a store does not touch the page at once. The first write schedules a
flush in a microtask, and the flush runs in this order:

1. Memos whose inputs changed are recomputed.
2. Template positions and effects that read a changed field run.
3. Callbacks given to `after_commit` run, where it is safe to read layout.

`flush_sync()` applies pending writes immediately, and `flushed().await`
resolves after the next flush.

## Styles, shadow roots and portals

A `Sheet` is a stylesheet that is constructed once for the page.
`sheet.adopt(&node)` has the document or shadow root that holds `node` adopt it,
and does nothing if it already has.

```rust
use perspective_ui::{Root, Sheet, View, mount, html};
use web_sys::Node;

static STYLE: Sheet = Sheet::new("p { color: rebeccapurple; }");

fn show(shadow_root: &Node) -> Root {
    STYLE.adopt(shadow_root);
    mount(shadow_root, || -> View { html! { <p>"Styled"</p> } })
}
```

`Portal` is a component that shows its children in the top layer of the page, in
a shadow root of their own, which is what menus, tooltips and dialogs need.
