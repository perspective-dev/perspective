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

use std::rc::Rc;

/// A shared function of one argument, which two holders compare by identity.
pub struct Callback<IN, OUT = ()>(Rc<dyn Fn(IN) -> OUT>);

impl<IN, OUT> Clone for Callback<IN, OUT> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<IN, OUT> PartialEq for Callback<IN, OUT> {
    #[allow(ambiguous_wide_pointer_comparisons)]
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<IN, OUT> std::fmt::Debug for Callback<IN, OUT> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Callback<_>")
    }
}

impl<IN, OUT, F: Fn(IN) -> OUT + 'static> From<F> for Callback<IN, OUT> {
    fn from(f: F) -> Self {
        Self(Rc::new(f))
    }
}

impl<IN, OUT: Default + 'static> Default for Callback<IN, OUT> {
    fn default() -> Self {
        Self::noop()
    }
}

impl<IN, OUT> Callback<IN, OUT> {
    /// Call the function with `value`.
    pub fn emit(&self, value: IN) -> OUT {
        (self.0)(value)
    }

    /// A callback which does nothing.
    pub fn noop() -> Self
    where
        OUT: Default + 'static,
    {
        Self(Rc::new(|_| OUT::default()))
    }
}

impl<IN: 'static, OUT: 'static> Callback<IN, OUT> {
    /// A callback which passes what `f` makes of its argument to this one.
    pub fn reform<T, F: Fn(T) -> IN + 'static>(&self, f: F) -> Callback<T, OUT> {
        let this = self.clone();
        Callback(Rc::new(move |x| this.emit(f(x))))
    }
}
