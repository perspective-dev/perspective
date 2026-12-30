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

use wasm_bindgen::JsValue;

use crate::flow::Context;
use crate::scope::{self, ScopeInner};
use crate::{dom, observer};

const TEXT: u8 = 0;
const ATTR: u8 = 1;
const PROP: u8 = 2;
const CLASS: u8 = 3;
const LIVE: u8 = 4;

/// A value a template position can show.
#[derive(Clone, Debug, PartialEq)]
pub enum BindValue {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Js(JsValue),
}

impl BindValue {
    fn write(&self, nodes: &JsValue, part: &Part) {
        let Part { kind, index, name } = *part;
        match self {
            Self::Null => dom::write(nodes, index, kind, name, &JsValue::NULL),
            Self::Bool(x) => dom::write(nodes, index, kind, name, &JsValue::from_bool(*x)),
            Self::Num(x) => dom::write_num(nodes, index, kind, name, *x),
            Self::Str(x) => dom::write_str(nodes, index, kind, name, x),
            Self::Js(x) => dom::write(nodes, index, kind, name, x),
        }
    }

    /// Whether a new copy of a template already shows this value.
    fn is_blank(&self, kind: u8) -> bool {
        match self {
            Self::Null => kind != PROP && kind != LIVE,
            Self::Bool(false) => kind == ATTR || kind == CLASS,
            _ => false,
        }
    }
}

impl From<bool> for BindValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<String> for BindValue {
    fn from(value: String) -> Self {
        Self::Str(value)
    }
}

impl From<&str> for BindValue {
    fn from(value: &str) -> Self {
        Self::Str(value.to_owned())
    }
}

impl From<&String> for BindValue {
    fn from(value: &String) -> Self {
        Self::Str(value.clone())
    }
}

impl From<Rc<str>> for BindValue {
    fn from(value: Rc<str>) -> Self {
        Self::Str(value.as_ref().to_owned())
    }
}

impl From<char> for BindValue {
    fn from(value: char) -> Self {
        Self::Str(value.to_string())
    }
}

impl From<JsValue> for BindValue {
    fn from(value: JsValue) -> Self {
        Self::Js(value)
    }
}

impl<T: Into<BindValue>> From<Option<T>> for BindValue {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Null, Into::into)
    }
}

macro_rules! from_number {
    ($($ty:ty),*) => {
        $(
            impl From<$ty> for BindValue {
                fn from(value: $ty) -> Self {
                    Self::Num(value as f64)
                }
            }
        )*
    };
}

from_number!(i8, i16, i32, isize, u8, u16, u32, usize, f32, f64);

impl From<i64> for BindValue {
    fn from(value: i64) -> Self {
        Self::Str(value.to_string())
    }
}

impl From<u64> for BindValue {
    fn from(value: u64) -> Self {
        Self::Str(value.to_string())
    }
}

/// One dynamic position of a template: what it writes, at which marked
/// node, under which of the template's names.
#[doc(hidden)]
pub struct Part {
    kind: u8,
    index: u32,
    name: u32,
}

impl Part {
    pub const fn text(index: u32) -> Self {
        Self {
            kind: TEXT,
            index,
            name: 0,
        }
    }

    pub const fn attr(index: u32, name: u32) -> Self {
        Self {
            kind: ATTR,
            index,
            name,
        }
    }

    pub const fn prop(index: u32, name: u32) -> Self {
        Self {
            kind: PROP,
            index,
            name,
        }
    }

    /// A property the user can change, which is compared with what the
    /// element holds.
    pub const fn live(index: u32, name: u32) -> Self {
        Self {
            kind: LIVE,
            index,
            name,
        }
    }

    pub const fn class(index: u32, name: u32) -> Self {
        Self {
            kind: CLASS,
            index,
            name,
        }
    }
}

/// The values one run of a group computes, each written to its position
/// if it differs from the value shown there.
pub(crate) struct Values<'a> {
    nodes: &'a JsValue,
    parts: &'static [Part],
    shown: &'a mut Vec<BindValue>,
    wanted: u64,
    at: usize,
}

impl Values<'_> {
    /// Whether position `index` is to compute its value in this run.
    pub(crate) fn wants(&mut self, index: usize) -> bool {
        let part = index.min(63);
        let wanted = self.wanted >> part & 1 != 0;
        if wanted {
            self.at = index;
            observer::enter_part(part as u8);
        }

        wanted
    }

    /// Take the value of the next position.
    pub(crate) fn push(&mut self, value: BindValue) {
        let index = self.at;
        self.at += 1;
        let Some(part) = self.parts.get(index) else {
            return;
        };

        let changed = match self.shown.get(index) {
            Some(shown) => *shown != value,
            None => !value.is_blank(part.kind),
        };

        if changed || part.kind == LIVE {
            value.write(self.nodes, part);
        }

        match self.shown.get_mut(index) {
            Some(shown) => *shown = value,
            None => self.shown.push(value),
        }
    }
}

/// Keep `parts` showing what `context` gives for slot `first`, writing only
/// the values which changed.
pub(crate) fn group(
    scope: &Rc<ScopeInner>,
    nodes: Rc<JsValue>,
    parts: &'static [Part],
    first: usize,
    context: Rc<Context>,
) {
    let shown = RefCell::new(Vec::<BindValue>::new());
    let owner = Rc::downgrade(scope);
    scope.effect(Box::new(move || {
        let Some(owner) = owner.upgrade() else {
            return;
        };

        let _within = scope::within(owner);
        let mut shown = shown.borrow_mut();
        let mut values = Values {
            nodes: &nodes,
            parts,
            shown: &mut shown,
            wanted: observer::wanted(),
            at: 0,
        };

        context.values(first, &mut values);
    }));
}
