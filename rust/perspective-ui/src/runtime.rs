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
use std::rc::Rc;

use futures::channel::oneshot;

use crate::observer::{Kind, ObserverInner, untrack};
use crate::store::Source;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Phase {
    #[default]
    Idle,
    Notify,
    Memos,
    Bindings,
    AfterCommit,
}

type Queue = RefCell<Vec<Rc<ObserverInner>>>;

#[derive(Default)]
pub(crate) struct Runtime {
    pub(crate) current: RefCell<Option<Rc<ObserverInner>>>,
    batch_depth: Cell<u32>,
    building: Cell<u32>,
    phase: Cell<Phase>,
    scheduled: Cell<bool>,
    next_order: Cell<u64>,
    notifiers: Queue,
    memos: Queue,
    effects: Queue,
    after_commit: RefCell<Vec<Box<dyn FnOnce()>>>,
    flushed: RefCell<Vec<oneshot::Sender<()>>>,
}

thread_local! {
    static RUNTIME: Runtime = Runtime::default();
}

impl Runtime {
    fn is_idle(&self) -> bool {
        self.batch_depth.get() == 0 && self.phase.get() == Phase::Idle
    }

    fn has_work(&self) -> bool {
        !self.notifiers.borrow().is_empty()
            || !self.memos.borrow().is_empty()
            || !self.effects.borrow().is_empty()
            || !self.after_commit.borrow().is_empty()
            || !self.flushed.borrow().is_empty()
    }

    fn queue(&self, queue: &Queue, observer: Rc<ObserverInner>) {
        if !observer.queued.replace(true) {
            queue.borrow_mut().push(observer);
        }
    }

    fn stale(&self, observer: Rc<ObserverInner>) {
        if observer.stale.replace(true) {
            return;
        }

        if let Some(target) = observer.target() {
            for dependent in target.observers_of(u64::MAX) {
                if dependent.kind == Kind::Memo {
                    self.stale(dependent);
                }
            }
        }

        self.memos.borrow_mut().push(observer);
    }

    fn schedule(&self) {
        if self.is_idle()
            && !self.scheduled.get()
            && self.has_work()
            && platform::queue_microtask(run_scheduled)
        {
            self.scheduled.set(true);
        }
    }

    fn take(&self, queue: &Queue) -> Vec<Rc<ObserverInner>> {
        std::mem::take(&mut *queue.borrow_mut())
    }
}

pub(crate) fn with<T>(f: impl FnOnce(&Runtime) -> T) -> T {
    RUNTIME.with(f)
}

pub(crate) fn next_order() -> u64 {
    with(|rt| {
        let order = rt.next_order.get();
        rt.next_order.set(order + 1);
        order
    })
}

/// Tell the observers of `source` that the fields of `mask` changed.
pub(crate) fn mark(source: &Source, mask: u64) {
    let hit = source.observers_of(mask);
    let mut now = Vec::new();
    with(|rt| {
        debug_assert!(
            rt.phase.get() != Phase::Bindings || rt.building.get() > 0,
            "a store was swapped during the binding phase of a flush"
        );

        let immediate = rt.is_idle();
        for observer in hit {
            match observer.kind {
                Kind::Notify if immediate => now.push(observer),
                Kind::Notify => rt.queue(&rt.notifiers, observer),
                Kind::Memo => rt.stale(observer),
                Kind::Effect => {
                    observer.note(source, mask);
                    rt.queue(&rt.effects, observer);
                },
            }
        }

        rt.schedule();
    });

    for observer in now {
        observer.run();
    }
}

fn run_scheduled() {
    with(|rt| rt.scheduled.set(false));
    flush_now();
}

fn run_notifiers() {
    with(|rt| rt.phase.set(Phase::Notify));
    for observer in with(|rt| rt.take(&rt.notifiers)) {
        observer.queued.set(false);
        observer.run();
    }
}

fn run_memos() {
    with(|rt| rt.phase.set(Phase::Memos));
    loop {
        let mut memos = with(|rt| rt.take(&rt.memos));
        if memos.is_empty() {
            break;
        }

        memos.sort_by_key(|x| x.order);
        for memo in memos {
            if memo.stale.get() {
                memo.run();
            }
        }
    }
}

fn run_effects() {
    with(|rt| rt.phase.set(Phase::Bindings));
    loop {
        let mut effects = with(|rt| rt.take(&rt.effects));
        if effects.is_empty() {
            break;
        }

        effects.sort_by_cached_key(|x| x.position());
        for effect in effects {
            effect.queued.set(false);
            effect.run();
        }
    }
}

fn run_after_commit() {
    with(|rt| rt.phase.set(Phase::AfterCommit));
    let callbacks = with(|rt| std::mem::take(&mut *rt.after_commit.borrow_mut()));
    for callback in callbacks {
        callback();
    }

    let waiters = with(|rt| std::mem::take(&mut *rt.flushed.borrow_mut()));
    for waiter in waiters {
        let _ = waiter.send(());
    }
}

fn flush_now() {
    if with(|rt| rt.phase.get()) != Phase::Idle {
        return;
    }

    untrack(|| {
        loop {
            run_notifiers();
            run_memos();
            run_notifiers();
            run_effects();
            run_after_commit();
            if !with(|rt| rt.has_work()) {
                break;
            }
        }
    });

    with(|rt| rt.phase.set(Phase::Idle));
}

struct BatchGuard;

impl Drop for BatchGuard {
    fn drop(&mut self) {
        with(|rt| rt.batch_depth.set(rt.batch_depth.get() - 1));
    }
}

/// Run `f` with every store write held back, then apply them in one flush
/// when the outermost batch returns.
pub fn batch<T>(f: impl FnOnce() -> T) -> T {
    with(|rt| rt.batch_depth.set(rt.batch_depth.get() + 1));
    let guard = BatchGuard;
    let out = f();
    drop(guard);
    if with(|rt| rt.batch_depth.get()) == 0 {
        flush_now();
    }

    out
}

/// Lets stores be swapped during the binding phase of a flush, until dropped.
pub(crate) struct Building;

impl Drop for Building {
    fn drop(&mut self) {
        with(|rt| rt.building.set(rt.building.get() - 1));
    }
}

/// Mark what follows as the building of part of a view, which may swap
/// stores where a binding may not.
pub(crate) fn building() -> Building {
    with(|rt| rt.building.set(rt.building.get() + 1));
    Building
}

/// Apply every pending store write now.
pub fn flush_sync() {
    flush_now();
}

/// Resolves after the next flush completes.
pub fn flushed() -> impl Future<Output = ()> {
    let (sender, receiver) = oneshot::channel();
    with(|rt| {
        rt.flushed.borrow_mut().push(sender);
        rt.schedule();
    });

    async move {
        let _ = receiver.await;
    }
}

/// Run `f` after the bindings of the next flush, where layout may be read.
pub fn after_commit(f: impl FnOnce() + 'static) {
    with(|rt| {
        rt.after_commit.borrow_mut().push(Box::new(f));
        rt.schedule();
    });
}

/// Call `task` when the current synchronous segment ends, and say whether
/// this platform can.
pub(crate) fn queue_microtask(task: fn()) -> bool {
    platform::queue_microtask(task)
}

/// Run `f` without recording the stores it reads as dependencies.
pub fn untracked<T>(f: impl FnOnce() -> T) -> T {
    untrack(f)
}

#[cfg(target_arch = "wasm32")]
mod platform {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = queueMicrotask)]
        fn queue_microtask_js(task: &JsValue);
    }

    pub(super) fn queue_microtask(task: fn()) -> bool {
        queue_microtask_js(&Closure::once_into_js(task));
        true
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod platform {
    pub(super) fn queue_microtask(_task: fn()) -> bool {
        false
    }
}
