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
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Wake, Waker};

use crate::runtime::{batch, queue_microtask};

type Job = Pin<Box<dyn Future<Output = ()>>>;

struct Signal(AtomicBool);

impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.0.store(true, Ordering::Relaxed);
        schedule();
    }
}

/// A future which the library polls, each time as one batch.
pub(crate) struct Task {
    job: RefCell<Option<Job>>,
    done: Cell<bool>,
    signal: Arc<Signal>,
}

impl Task {
    fn poll(&self) {
        let Some(mut job) = self.job.borrow_mut().take() else {
            return;
        };

        let waker = Waker::from(self.signal.clone());
        let mut cx = Context::from_waker(&waker);
        batch(move || {
            if job.as_mut().poll(&mut cx).is_ready() || self.done.get() {
                self.done.set(true);
            } else {
                *self.job.borrow_mut() = Some(job);
            }
        });
    }

    /// Drop the future where it waits.
    pub(crate) fn abort(&self) {
        self.done.set(true);
        let job = self.job.borrow_mut().take();
        drop(job);
    }

    pub(crate) fn is_done(&self) -> bool {
        self.done.get()
    }
}

#[derive(Default)]
struct Tasks {
    list: RefCell<Vec<Rc<Task>>>,
    scheduled: Cell<bool>,
    running: Cell<bool>,
}

thread_local! {
    static TASKS: Tasks = Tasks::default();
}

fn schedule() {
    let _ = TASKS.try_with(|tasks| {
        if !tasks.running.get() && !tasks.scheduled.get() && queue_microtask(run_scheduled) {
            tasks.scheduled.set(true);
        }
    });
}

fn run_scheduled() {
    TASKS.with(|tasks| tasks.scheduled.set(false));
    poll_tasks();
}

/// Start polling `future` once the current synchronous segment has ended.
pub(crate) fn spawn(future: impl Future<Output = ()> + 'static) -> Rc<Task> {
    let task = Rc::new(Task {
        job: RefCell::new(Some(Box::pin(future))),
        done: Cell::new(false),
        signal: Arc::new(Signal(AtomicBool::new(true))),
    });

    TASKS.with(|tasks| tasks.list.borrow_mut().push(task.clone()));
    schedule();
    task
}

struct Running;

impl Drop for Running {
    fn drop(&mut self) {
        let _ = TASKS.try_with(|tasks| tasks.running.set(false));
    }
}

fn woken() -> Vec<Rc<Task>> {
    TASKS.with(|tasks| {
        let list = tasks.list.borrow();
        let woken = list
            .iter()
            .filter(|x| x.signal.0.swap(false, Ordering::Relaxed));

        woken.cloned().collect()
    })
}

/// Poll every task which can go on, until none can, which a browser does
/// by itself at the end of each synchronous segment.
pub fn poll_tasks() {
    if TASKS.with(|tasks| tasks.running.replace(true)) {
        return;
    }

    let running = Running;
    loop {
        let ready = woken();
        if ready.is_empty() {
            break;
        }

        for task in ready {
            task.poll();
        }

        TASKS.with(|tasks| tasks.list.borrow_mut().retain(|x| !x.done.get()));
    }

    drop(running);
}
