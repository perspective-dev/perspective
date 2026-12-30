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

use std::cell::Cell;
use std::rc::Rc;

use crate::event::{Event, Subscriber};

#[derive(Default)]
struct LedgerInner {
    count: Cell<u32>,
    changed: Event<u32>,
}

/// A count of the work in flight, which only the drop of a
/// [`LedgerGuard`] brings down.
///
/// A guard is moved into the future it accounts for, so the count falls
/// however that future ends: when it completes, when it fails, and when it is
/// dropped where it waits.
///
/// # Examples
///
/// ```
/// use perspective_ui::task::Ledger;
///
/// let ledger = Ledger::default();
/// let first = ledger.guard();
/// let second = ledger.guard();
/// assert_eq!(ledger.count(), 2);
/// drop(first);
/// drop(second);
/// assert!(ledger.is_empty());
/// ```
#[derive(Clone, Default)]
pub struct Ledger(Rc<LedgerInner>);

/// One unit of work in flight, to be moved into the future it accounts
/// for.
#[must_use]
pub struct LedgerGuard(Ledger);

impl Ledger {
    /// Count one more unit of work, until the guard is dropped.
    pub fn guard(&self) -> LedgerGuard {
        self.set(self.count() + 1);
        LedgerGuard(self.clone())
    }

    /// How much work is in flight.
    pub fn count(&self) -> u32 {
        self.0.count.get()
    }

    /// Whether nothing is in flight.
    pub fn is_empty(&self) -> bool {
        self.count() == 0
    }

    /// Emits the count itself each time it changes, so that a listener
    /// assigns it and never adds to it.
    pub fn changed(&self) -> Subscriber<u32> {
        self.0.changed.subscriber()
    }

    /// Resolves once nothing is in flight.
    pub async fn settle(&self) {
        while self.count() > 0 {
            if self.0.changed.next().await.is_err() {
                break;
            }
        }
    }

    fn set(&self, count: u32) {
        self.0.count.set(count);
        self.0.changed.emit(count);
    }
}

impl Drop for LedgerGuard {
    fn drop(&mut self) {
        let count = self.0.count();
        debug_assert!(count > 0, "a ledger was brought below zero");
        self.0.set(count.saturating_sub(1));
    }
}
