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

//! Tasks which a scope owns, and three ways to order work.
//!
//! [`Scope::spawn`](crate::Scope::spawn) runs a future as a task of a scope,
//! and gives its output to a callback only if the scope is still there. An
//! [`Abort`] says what becomes of a task whose scope is released while it
//! runs.
//!
//! Three types order work which overlaps:
//!
//! - A [`Queue`] runs operations one at a time, in the order they were
//!   submitted, and lets a later operation make an earlier one pointless.
//! - A [`Latest`] is a lock whose callers can share a run: of a burst of
//!   callers, one runs, one more runs after it, and the rest wait for that
//!   second run.
//! - A [`Ledger`] counts the work in flight, and tells when there is none.
//!
//! Each poll of a task is one [`batch`](crate::batch), so the store writes a
//! task makes between two awaits reach the page together.
//!
//! In a browser, tasks are polled when the current synchronous segment ends.
//! Elsewhere, as in a test, [`poll_tasks`] polls them.

mod latest;
mod ledger;
mod queue;
mod run;
mod spawn;

pub use self::latest::{Latest, Locked};
pub use self::ledger::{Ledger, LedgerGuard};
pub use self::queue::{Queue, QueueCx, QueueKind, Settled, Tail, Ticket};
pub use self::run::poll_tasks;
pub use self::spawn::{Abort, TaskCx};
pub(crate) use self::spawn::{Owned, spawn};
