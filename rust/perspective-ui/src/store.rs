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

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};

use crate::observer::ObserverInner;
use crate::runtime;

/// A state struct whose fields can be compared one by one, implemented by
/// `#[derive(Store)]`.
pub trait Fields: 'static {
    /// The mask of the fields of `next` which differ from this value's.
    fn changed(&self, next: &Self) -> u64;
}

/// The observers of one store.
pub(crate) struct Source {
    observers: RefCell<Vec<Weak<ObserverInner>>>,
    prune_at: Cell<usize>,
}

impl Source {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            observers: RefCell::default(),
            prune_at: Cell::new(8),
        })
    }

    pub(crate) fn subscribe(&self, observer: &Rc<ObserverInner>) {
        let mut observers = self.observers.borrow_mut();
        if observers.len() >= self.prune_at.get() {
            observers.retain(|x| x.strong_count() > 0);
            self.prune_at.set((observers.len() * 2).max(8));
        }

        observers.push(Rc::downgrade(observer));
    }

    pub(crate) fn unsubscribe(&self, observer: &Rc<ObserverInner>) {
        let ptr = Rc::as_ptr(observer);
        self.observers.borrow_mut().retain(|x| x.as_ptr() != ptr);
    }

    /// The live observers which read any field of `mask`.
    pub(crate) fn observers_of(&self, mask: u64) -> Vec<Rc<ObserverInner>> {
        let mut hit = Vec::new();
        self.observers.borrow_mut().retain(|x| match x.upgrade() {
            Some(observer) => {
                if observer.depends_on(self, mask) {
                    hit.push(observer);
                }

                true
            },
            None => false,
        });

        hit
    }

    fn track(self: &Rc<Self>, mask: u64) {
        runtime::with(|rt| {
            if let Some(observer) = rt.current.borrow().as_ref() {
                observer.depend(self, mask);
            }
        })
    }
}

struct StoreInner<S> {
    value: RefCell<Rc<S>>,
    source: Rc<Source>,
}

/// One immutable value, replaced whole, whose readers are told which of its
/// fields changed.
pub struct Store<S>(Rc<StoreInner<S>>);

impl<S> Clone for Store<S> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<S> PartialEq for Store<S> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<S: Fields + Default> Default for Store<S> {
    fn default() -> Self {
        Self::new(S::default())
    }
}

impl<S: fmt::Debug> fmt::Debug for Store<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Store")
            .field(&self.0.value.borrow())
            .finish()
    }
}

impl<S: Fields> Store<S> {
    /// A store which holds `value`.
    pub fn new(value: S) -> Self {
        Self(Rc::new(StoreInner {
            value: RefCell::new(Rc::new(value)),
            source: Source::new(),
        }))
    }

    /// The current value, read as a dependency on every field.
    pub fn get(&self) -> Rc<S> {
        self.0.source.track(u64::MAX);
        self.peek()
    }

    /// The current value, read without recording a dependency.
    pub fn peek(&self) -> Rc<S> {
        self.0.value.borrow().clone()
    }

    /// Replace the value and mark the observers of every field that differs.
    ///
    /// # Panics
    ///
    /// In a debug build, panics if a field changes while a flush is computing
    /// template positions and effects, which read stores and do not write
    /// them. Compute the value in a [`Memo`](crate::Memo), or write it from
    /// [`after_commit`](crate::after_commit).
    pub fn swap(&self, next: S) {
        let previous = self.peek();
        let mask = previous.changed(&next);
        *self.0.value.borrow_mut() = Rc::new(next);
        if mask != 0 {
            runtime::mark(&self.0.source, mask);
        }
    }

    /// Replace the value with one computed from the current value.
    ///
    /// # Panics
    ///
    /// As [`Store::swap`].
    pub fn update(&self, f: impl FnOnce(&S) -> S) {
        let next = f(&self.peek());
        self.swap(next);
    }

    #[doc(hidden)]
    pub fn read<T>(&self, mask: u64, f: impl FnOnce(&S) -> T) -> T {
        self.0.source.track(mask);
        f(&self.peek())
    }

    pub(crate) fn source(&self) -> &Rc<Source> {
        &self.0.source
    }
}

/// A single value held as a one-field store.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Value<T>(pub T);

impl<T: PartialEq + 'static> Fields for Value<T> {
    fn changed(&self, next: &Self) -> u64 {
        (self.0 != next.0) as u64
    }
}

impl<T: PartialEq + Clone + 'static> Store<Value<T>> {
    /// The current value, read as a dependency.
    pub fn value(&self) -> T {
        self.read(1, |x| x.0.clone())
    }

    /// Replace the value, as [`Store::swap`] does.
    pub fn set(&self, value: T) {
        self.swap(Value(value));
    }
}
