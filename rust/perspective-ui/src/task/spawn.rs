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

use std::any::Any;
use std::cell::Cell;
use std::future::Future;
use std::rc::{Rc, Weak};

use super::run::{self, Task};
use crate::scope::ScopeInner;

/// What becomes of a task which is still running when its scope is
/// released.
///
/// # Examples
///
/// A task which is let run on asks whether its scope is still there before
/// it acts on what it waited for:
///
/// ```
/// use std::cell::Cell;
/// use std::rc::Rc;
///
/// use futures::channel::oneshot;
/// use perspective_ui::Scope;
/// use perspective_ui::task::{Abort, poll_tasks};
///
/// let scope = Scope::new();
/// let wrote = Rc::new(Cell::new(false));
/// let (sender, receiver) = oneshot::channel::<()>();
/// scope.spawn(
///     Abort::AtCheckpoint,
///     {
///         let wrote = wrote.clone();
///         move |cx| async move {
///             let _ = receiver.await;
///             if cx.is_live() {
///                 wrote.set(true);
///             }
///         }
///     },
///     |()| {},
/// );
///
/// poll_tasks();
/// drop(scope);
/// sender.send(()).unwrap();
/// poll_tasks();
/// assert!(!wrote.get());
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Abort {
    /// Its future is dropped where it waits, which is safe only for work
    /// that leaves nothing behind.
    Drop,

    /// Its future runs on, and asks [`TaskCx::is_live`] where it can stop
    /// safely.
    #[default]
    AtCheckpoint,
}

/// What a running task can ask of the scope which spawned it.
#[derive(Clone)]
pub struct TaskCx(Weak<dyn Any>);

impl TaskCx {
    /// Whether the scope is still there to take the task's output.
    pub fn is_live(&self) -> bool {
        self.0.strong_count() > 0
    }
}

/// A task of a scope, with the slot which holds what takes its output.
pub(crate) struct Owned {
    slot: Rc<dyn Any>,
    task: Rc<Task>,
    abort: Abort,
}

impl Owned {
    pub(crate) fn is_done(&self) -> bool {
        self.task.is_done()
    }

    pub(crate) fn release(self) {
        let Owned { slot, task, abort } = self;
        drop(slot);
        if abort == Abort::Drop {
            task.abort();
        }
    }
}

type Slot<T> = Cell<Option<Box<dyn FnOnce(T)>>>;

/// Run the future `task` makes, and call `on_done` with its output if
/// `scope` has not been released by then.
pub(crate) fn spawn<T, F, Fut>(
    scope: &ScopeInner,
    abort: Abort,
    task: F,
    on_done: Box<dyn FnOnce(T)>,
) where
    T: 'static,
    F: FnOnce(TaskCx) -> Fut,
    Fut: Future<Output = T> + 'static,
{
    let slot: Rc<Slot<T>> = Rc::new(Cell::new(Some(on_done)));
    let weak = Rc::downgrade(&slot);
    let slot: Rc<dyn Any> = slot;
    let future = task(TaskCx(Rc::downgrade(&slot)));
    let task = run::spawn(async move {
        let out = future.await;
        if let Some(on_done) = weak.upgrade().and_then(|slot| slot.take()) {
            on_done(out);
        }
    });

    scope.own_task(Owned { slot, task, abort });
}
