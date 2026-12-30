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

//! Events with synchronous listeners, for telling other parts of a program
//! that something happened.
//!
//! An [`Event`] is not a store: emitting it calls its listeners at once, in
//! the order they were added, and nothing is kept afterwards. The owner of an
//! event keeps the `Event` and hands out a [`Subscriber`], which can listen
//! and cannot emit.
//!
//! # Examples
//!
//! ```
//! use std::cell::RefCell;
//! use std::rc::Rc;
//!
//! use perspective_ui::event::Event;
//!
//! let saved = Event::<String>::default();
//! let seen = Rc::new(RefCell::new(Vec::new()));
//! let subscription = saved.subscriber().add_listener({
//!     let seen = seen.clone();
//!     move |name| seen.borrow_mut().push(name)
//! });
//!
//! saved.emit("first".to_owned());
//! drop(subscription);
//! saved.emit("second".to_owned());
//! assert_eq!(*seen.borrow(), ["first"]);
//! ```

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use futures::channel::oneshot::{Canceled, channel};

type Listeners<T> = Vec<(usize, Rc<dyn Fn(T)>)>;

type OnceListeners<T> = Vec<Box<dyn FnOnce(T)>>;

struct EventInner<T> {
    next_key: Cell<usize>,
    listeners: RefCell<Listeners<T>>,
    once: RefCell<OnceListeners<T>>,
}

impl<T> Default for EventInner<T> {
    fn default() -> Self {
        Self {
            next_key: Cell::new(0),
            listeners: RefCell::default(),
            once: RefCell::default(),
        }
    }
}

impl<T: Clone + 'static> EventInner<T> {
    fn is_listening(&self, key: usize) -> bool {
        self.listeners.borrow().iter().any(|x| x.0 == key)
    }

    fn emit(&self, value: T) {
        let listeners = self.listeners.borrow().clone();
        for (key, listener) in listeners {
            if self.is_listening(key) {
                listener(value.clone());
            }
        }

        let once = std::mem::take(&mut *self.once.borrow_mut());
        for listener in once {
            listener(value.clone());
        }
    }

    fn add_listener(self: &Rc<Self>, listener: Rc<dyn Fn(T)>) -> Subscription {
        let key = self.next_key.get();
        self.next_key.set(key + 1);
        self.listeners.borrow_mut().push((key, listener));
        let inner = Rc::downgrade(self);
        Subscription(Some(Box::new(move || {
            if let Some(inner) = inner.upgrade() {
                inner.listeners.borrow_mut().retain(|x| x.0 != key);
            }
        })))
    }
}

/// An occurrence with synchronous listeners, called in the order they were
/// added.
pub struct Event<T>(Rc<EventInner<T>>);

impl<T> Default for Event<T> {
    fn default() -> Self {
        Self(Rc::default())
    }
}

impl<T: Clone + 'static> Event<T> {
    /// Call every listener with `value`.
    pub fn emit(&self, value: T) {
        self.0.emit(value);
    }

    /// Add a listener, which is removed when the [`Subscription`] is dropped.
    pub fn add_listener(&self, listener: impl Fn(T) + 'static) -> Subscription {
        self.0.add_listener(Rc::new(listener))
    }

    /// The value of the next [`Event::emit`].
    pub async fn next(&self) -> Result<T, Canceled> {
        let (sender, receiver) = channel::<T>();
        self.0.once.borrow_mut().push(Box::new(move |x| {
            let _ = sender.send(x);
        }));

        receiver.await
    }

    /// A handle which can listen to this event and cannot emit it.
    #[must_use]
    pub fn subscriber(&self) -> Subscriber<T> {
        Subscriber(Rc::downgrade(&self.0))
    }
}

/// The listening half of an [`Event`].
pub struct Subscriber<T>(Weak<EventInner<T>>);

impl<T> Clone for Subscriber<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: Clone + 'static> Subscriber<T> {
    /// Add a listener, which is removed when the [`Subscription`] is dropped.
    pub fn add_listener(&self, listener: impl Fn(T) + 'static) -> Subscription {
        match self.0.upgrade() {
            Some(inner) => inner.add_listener(Rc::new(listener)),
            None => Subscription(None),
        }
    }
}

/// Keeps one listener of an [`Event`] registered until dropped.
#[must_use]
pub struct Subscription(Option<Box<dyn FnOnce()>>);

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(remove) = self.0.take() {
            remove();
        }
    }
}
