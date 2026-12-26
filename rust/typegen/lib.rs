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

//! TypeScript declarations and a Python `TypedDict` module from the JSON
//! Schemas schemars derives for Perspective's config types.

mod ir;
mod py;
mod ts;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fmt;

pub use schemars::Schema;

/// The exported root types of one output and every definition reachable from
/// them.
pub struct Bundle {
    /// The exported root definition names, in output order.
    pub roots: Vec<String>,

    /// Every definition by name, the roots included.
    pub definitions: BTreeMap<String, Schema>,
}

/// A schema this crate does not translate, located by definition and keyword
/// path.
#[derive(Debug)]
pub struct Error {
    /// The definition the schema belongs to.
    pub definition: String,

    /// The JSON pointer of the schema within its definition.
    pub path: String,

    /// What is unsupported.
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` at `{}`: {}",
            self.definition, self.path, self.message
        )
    }
}

impl std::error::Error for Error {}

/// One `.d.ts` file per definition reachable from the roots and an `index.d.ts`
/// exporting the roots, keyed by file name.
pub fn typescript(bundle: &Bundle) -> Result<BTreeMap<String, String>, Error> {
    Ok(ts::emit(&ir::Model::parse(bundle)?))
}

/// One key of a `TypedDict` in a generated Python module.
#[derive(Clone, Debug, PartialEq)]
pub struct PythonField {
    /// The key.
    pub name: String,

    /// Its type without `None`, unless that is an inline object.
    pub ty: Option<String>,
}

/// Every name the Python module of `bundle` declares, with its keys when it is
/// a `TypedDict`.
pub fn python_names(bundle: &Bundle) -> Result<BTreeMap<String, Vec<PythonField>>, Error> {
    Ok(py::names(&ir::Model::parse(bundle)?))
}

/// A Python module declaring a `TypedDict` or alias per definition reachable
/// from the roots.
pub fn python(bundle: &Bundle) -> Result<String, Error> {
    py::emit(&ir::Model::parse(bundle)?)
}
