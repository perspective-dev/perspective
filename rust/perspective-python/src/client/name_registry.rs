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

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

use perspective_client::ClientError;
use pyo3::prelude::*;

use crate::py_err::ResultTClientErrorExt;

/// The names held by this process's live `Client`s and the last id generated.
static REGISTRY: LazyLock<Mutex<(HashSet<String>, u32)>> = LazyLock::new(Mutex::default);

fn registry() -> MutexGuard<'static, (HashSet<String>, u32)> {
    REGISTRY.lock().unwrap_or_else(|x| x.into_inner())
}

/// A `Client` name held in the registry until released or dropped.
pub struct NameGuard {
    name: String,
    released: AtomicBool,
}

impl NameGuard {
    /// Hold `name`, or a generated name which is free, rejecting a name another
    /// live `Client` of this process holds.
    pub fn claim(name: Option<String>) -> PyResult<Self> {
        let mut registry = registry();
        let (names, id) = &mut *registry;
        let name = match name {
            Some(name) if names.contains(&name) => {
                return Err(ClientError::DuplicateNameError(name)).into_pyerr();
            },
            Some(name) => name,
            None => loop {
                *id += 1;
                let name = format!("client-{id}");
                if !names.contains(&name) {
                    break name;
                }
            },
        };

        names.insert(name.clone());
        Ok(NameGuard {
            name,
            released: AtomicBool::new(false),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Return the name to the registry, once.
    pub fn release(&self) {
        if !self.released.swap(true, Ordering::SeqCst) {
            registry().0.remove(&self.name);
        }
    }
}

impl Drop for NameGuard {
    fn drop(&mut self) {
        self.release();
    }
}
