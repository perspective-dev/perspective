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

//! A reducer whose handler can reach itself from a callback or a task.

use std::cell::RefCell;
use std::rc::Rc;

use perspective_ui::{Dispatch, Dyn, Fields, Scope, Store};

/// A store of `model` which changes only by a message sent through the
/// returned [`Dispatch`], which `update` is also given.
pub fn reducer<M: Fields, A: 'static>(
    scope: &Scope,
    model: M,
    update: impl Fn(&M, A, &Dispatch<A>) -> M + 'static,
) -> (Store<M>, Dispatch<A>) {
    let link: Rc<RefCell<Option<Dispatch<A>>>> = Rc::default();
    let (store, dispatch) = scope.reducer(model, {
        let link = link.clone();
        move |model: &M, msg, _| {
            let link = link.borrow().clone();
            match link {
                Some(link) => update(model, msg, &link),
                None => unreachable!("a message was sent before its reducer was made"),
            }
        }
    });

    *link.borrow_mut() = Some(dispatch.clone());
    (store, dispatch)
}

/// The part of `props` which `f` picks, which changes only when its value
/// does.
pub fn field<P: 'static, T: PartialEq + Clone + 'static>(
    props: &Dyn<P>,
    f: impl Fn(P) -> T + 'static,
) -> Dyn<T> {
    let props = props.clone();
    let memo = Scope::current().memo(move || f(props.get()));
    Dyn::new(move || memo.get())
}
