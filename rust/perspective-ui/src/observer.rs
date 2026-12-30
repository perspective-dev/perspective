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
use std::rc::{Rc, Weak};

use crate::runtime;
use crate::scope::ScopeInner;
use crate::store::{Source, Store, Value};

/// When an observer hears that a store it read has changed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// At the swap, or at the end of the batch the swap is in.
    Notify,

    /// In the memo phase of the next flush, or sooner when it is read.
    Memo,

    /// In the binding phase of the next flush.
    Effect,
}

struct Dep {
    source: Weak<Source>,
    mask: u64,
    part: u8,
}

pub(crate) struct ObserverInner {
    pub(crate) kind: Kind,
    pub(crate) order: u64,
    pub(crate) queued: Cell<bool>,
    pub(crate) stale: Cell<bool>,
    body: Box<dyn Fn()>,
    deps: RefCell<Vec<Dep>>,
    disposed: Cell<bool>,
    target: RefCell<Weak<Source>>,
    scope: RefCell<Weak<ScopeInner>>,
    part: Cell<u8>,
    dirty: Cell<u64>,
    wanted: Cell<u64>,
}

impl ObserverInner {
    pub(crate) fn new(kind: Kind, body: Box<dyn Fn()>) -> Rc<Self> {
        Rc::new(Self {
            kind,
            order: runtime::next_order(),
            queued: Cell::new(false),
            stale: Cell::new(false),
            body,
            deps: RefCell::default(),
            disposed: Cell::new(false),
            target: RefCell::default(),
            scope: RefCell::default(),
            part: Cell::new(0),
            dirty: Cell::new(0),
            wanted: Cell::new(u64::MAX),
        })
    }

    pub(crate) fn depends_on(&self, source: &Source, mask: u64) -> bool {
        let ptr = source as *const Source;
        self.deps
            .borrow()
            .iter()
            .any(|x| x.source.as_ptr() == ptr && x.mask & mask != 0)
    }

    /// Mark the parts of this observer which read a field of `mask` to run
    /// again.
    pub(crate) fn note(&self, source: &Source, mask: u64) {
        let ptr = source as *const Source;
        let mut dirty = self.dirty.get();
        for dep in self.deps.borrow().iter() {
            if dep.source.as_ptr() == ptr && dep.mask & mask != 0 {
                dirty |= 1 << dep.part;
            }
        }

        self.dirty.set(dirty);
    }

    pub(crate) fn depend(self: &Rc<Self>, source: &Rc<Source>, mask: u64) {
        let ptr = Rc::as_ptr(source);
        let part = self.part.get();
        let mut deps = self.deps.borrow_mut();
        let mut subscribed = false;
        for dep in deps.iter_mut().filter(|x| x.source.as_ptr() == ptr) {
            if dep.part == part {
                dep.mask |= mask;
                return;
            }

            subscribed = true;
        }

        deps.push(Dep {
            source: Rc::downgrade(source),
            mask,
            part,
        });

        if !subscribed {
            source.subscribe(self);
        }
    }

    fn prune(self: &Rc<Self>) {
        let mut deps = self.deps.borrow_mut();
        let mut at = 0;
        while at < deps.len() {
            if deps[at].mask != 0 {
                at += 1;
                continue;
            }

            let source = deps.swap_remove(at).source;
            if deps.iter().all(|x| !x.source.ptr_eq(&source))
                && let Some(source) = source.upgrade()
            {
                source.unsubscribe(self);
            }
        }
    }

    pub(crate) fn run(self: &Rc<Self>) {
        if self.disposed.get() {
            return;
        }

        match self.kind {
            Kind::Notify => (self.body)(),
            Kind::Memo | Kind::Effect => {
                self.stale.set(false);
                let dirty = self.dirty.take();
                self.wanted.set(if dirty == 0 { u64::MAX } else { dirty });
                self.part.set(0);
                track(self, || (self.body)());
            },
        }
    }

    pub(crate) fn dispose(&self) {
        self.disposed.set(true);
    }

    /// The store a memo writes, whose readers are stale when the memo is.
    pub(crate) fn target(&self) -> Option<Rc<Source>> {
        self.target.borrow().upgrade()
    }

    pub(crate) fn set_scope(&self, scope: &Rc<ScopeInner>) {
        *self.scope.borrow_mut() = Rc::downgrade(scope);
    }

    /// This observer's place in flush order: its scope's path, then its age.
    pub(crate) fn position(&self) -> (Vec<usize>, u64) {
        let path = self
            .scope
            .borrow()
            .upgrade()
            .map(|x| x.path())
            .unwrap_or_default();

        (path, self.order)
    }
}

struct Restore(Option<Rc<ObserverInner>>);

impl Drop for Restore {
    fn drop(&mut self) {
        let previous = self.0.take();
        runtime::with(|rt| *rt.current.borrow_mut() = previous);
    }
}

/// Run `f` with `observer` recording every store field it reads, in place
/// of what the parts of it which run again had read.
pub(crate) fn track<T>(observer: &Rc<ObserverInner>, f: impl FnOnce() -> T) -> T {
    let wanted = observer.wanted.get();
    for dep in observer.deps.borrow_mut().iter_mut() {
        if wanted >> dep.part & 1 != 0 {
            dep.mask = 0;
        }
    }

    let previous = runtime::with(|rt| rt.current.replace(Some(observer.clone())));
    let restore = Restore(previous);
    let out = f();
    drop(restore);
    observer.prune();
    out
}

/// The parts of the observer now running which are to run again.
pub(crate) fn wanted() -> u64 {
    runtime::with(|rt| {
        let current = rt.current.borrow();
        current.as_ref().map_or(u64::MAX, |x| x.wanted.get())
    })
}

/// Count what the observer now running reads from here on as read by
/// `part` of it.
pub(crate) fn enter_part(part: u8) {
    runtime::with(|rt| {
        if let Some(observer) = rt.current.borrow().as_ref() {
            observer.part.set(part);
        }
    })
}

/// Run `f` with no observer recording what it reads.
pub(crate) fn untrack<T>(f: impl FnOnce() -> T) -> T {
    let previous = runtime::with(|rt| rt.current.take());
    let _restore = Restore(previous);
    f()
}

/// A reader of stores which is told when a field it read changes, until it is
/// dropped.
pub struct Observer(pub(crate) Rc<ObserverInner>);

impl Observer {
    /// An observer which calls `on_change` as soon as a field read under
    /// [`Observer::track`] changes, and which must not read stores itself.
    pub fn notifier(on_change: impl Fn() + 'static) -> Self {
        Self(ObserverInner::new(Kind::Notify, Box::new(on_change)))
    }

    /// An observer which runs `body` now, and again in the binding phase of
    /// each flush after a field it read changes.
    pub fn effect(body: impl Fn() + 'static) -> Self {
        let observer = Self(ObserverInner::new(Kind::Effect, Box::new(body)));
        observer.0.run();
        observer
    }

    /// Run `f`, replacing the fields this observer depends on with the ones
    /// `f` reads.
    pub fn track<T>(&self, f: impl FnOnce() -> T) -> T {
        track(&self.0, f)
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

struct MemoInner<T> {
    value: Store<Value<Option<T>>>,
    observer: Observer,
}

/// A value computed from stores, recomputed when a field it read changes and
/// reported as changed only when the result differs.
pub struct Memo<T>(Rc<MemoInner<T>>);

impl<T> Clone for Memo<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: PartialEq + Clone + 'static> Memo<T> {
    pub fn new(compute: impl Fn() -> T + 'static) -> Self {
        let value = Store::new(Value(None));
        let body = {
            let value = value.clone();
            move || {
                let next = compute();
                let _own = runtime::building();
                value.set(Some(next));
            }
        };

        let observer = Observer(ObserverInner::new(Kind::Memo, Box::new(body)));
        *observer.0.target.borrow_mut() = Rc::downgrade(value.source());
        observer.0.run();
        Self(Rc::new(MemoInner { value, observer }))
    }

    /// The current result, read as a dependency.
    pub fn get(&self) -> T {
        if self.0.observer.0.stale.get() {
            self.0.observer.0.run();
        }

        self.0.value.value().unwrap()
    }

    pub(crate) fn observer(&self) -> &Rc<ObserverInner> {
        &self.0.observer.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{self, flush_sync};
    use crate::store::Fields;

    #[derive(Clone, PartialEq)]
    struct Pair {
        a: u32,
        b: u32,
    }

    impl Fields for Pair {
        fn changed(&self, next: &Self) -> u64 {
            (self.a != next.a) as u64 | ((self.b != next.b) as u64) << 1
        }
    }

    #[test]
    fn a_memo_recomputed_by_a_binding_may_write_its_result() {
        let source = Store::new(Value(1u32));
        let trigger = Store::new(Value(false));
        let memo = Memo::new({
            let source = source.clone();
            move || source.value()
        });

        let seen = Rc::new(Cell::new(0));
        let _builder = Observer::effect({
            let source = source.clone();
            let trigger = trigger.clone();
            move || {
                if trigger.value() {
                    let _building = runtime::building();
                    source.set(2);
                }
            }
        });

        let _reader = Observer::effect({
            let trigger = trigger.clone();
            let memo = memo.clone();
            let seen = seen.clone();
            move || {
                trigger.value();
                seen.set(memo.get());
            }
        });

        trigger.set(true);
        flush_sync();
        assert_eq!(seen.get(), 2);
    }

    struct Probe {
        first: Store<Pair>,
        second: Store<Pair>,
        second_mask: Rc<Cell<u64>>,
        ran: Rc<RefCell<Vec<u8>>>,
        _observer: Observer,
    }

    impl Probe {
        fn new(shared: bool) -> Self {
            let first = Store::new(Pair { a: 0, b: 0 });
            let second = if shared {
                first.clone()
            } else {
                Store::new(Pair { a: 0, b: 0 })
            };

            let second_mask = Rc::new(Cell::new(2));
            let ran = Rc::new(RefCell::new(Vec::new()));
            let observer = Observer::effect({
                let reads = [
                    (first.clone(), None),
                    (second.clone(), Some(second_mask.clone())),
                ];
                let ran = ran.clone();
                move || {
                    let wanted = wanted();
                    for (part, (store, mask)) in reads.iter().enumerate() {
                        if wanted >> part & 1 != 0 {
                            enter_part(part as u8);
                            let mask = mask.as_ref().map_or(1, |x| x.get());
                            if mask != 0 {
                                store.read(mask, |_| ());
                            }

                            ran.borrow_mut().push(part as u8);
                        }
                    }
                }
            });

            Self {
                first,
                second,
                second_mask,
                ran,
                _observer: observer,
            }
        }

        fn after(&self, change: impl FnOnce()) -> Vec<u8> {
            self.ran.borrow_mut().clear();
            change();
            flush_sync();
            self.ran.borrow().clone()
        }
    }

    #[test]
    fn a_change_runs_only_the_parts_which_read_it() {
        let probe = Probe::new(true);
        assert_eq!(*probe.ran.borrow(), [0, 1]);
        assert_eq!(probe.after(|| probe.first.swap(Pair { a: 1, b: 0 })), [0]);
        assert_eq!(probe.after(|| probe.first.swap(Pair { a: 1, b: 1 })), [1]);
        assert_eq!(probe.after(|| probe.first.swap(Pair { a: 2, b: 2 })), [
            0, 1
        ]);
        assert_eq!(probe.after(|| probe.first.swap(Pair { a: 2, b: 2 })), []);
    }

    #[test]
    fn changes_before_one_flush_add_up() {
        let probe = Probe::new(true);
        let ran = probe.after(|| {
            probe.first.swap(Pair { a: 1, b: 0 });
            probe.first.swap(Pair { a: 1, b: 1 });
        });

        assert_eq!(ran, [0, 1]);
    }

    #[test]
    fn a_part_which_runs_again_replaces_only_its_own_reads() {
        let probe = Probe::new(true);
        probe.second_mask.set(0);
        assert_eq!(probe.after(|| probe.first.swap(Pair { a: 0, b: 1 })), [1]);
        assert_eq!(probe.after(|| probe.first.swap(Pair { a: 0, b: 2 })), []);
        assert_eq!(probe.after(|| probe.first.swap(Pair { a: 1, b: 2 })), [0]);
        probe.second_mask.set(1);
        assert_eq!(probe.after(|| probe.first.swap(Pair { a: 2, b: 2 })), [0]);
    }

    #[test]
    fn an_observer_leaves_a_store_which_no_part_of_it_reads() {
        let probe = Probe::new(false);
        let observers = |store: &Store<Pair>| store.source().observers_of(u64::MAX).len();
        assert_eq!((observers(&probe.first), observers(&probe.second)), (1, 1));
        probe.second_mask.set(0);
        assert_eq!(probe.after(|| probe.second.swap(Pair { a: 0, b: 1 })), [1]);
        assert_eq!((observers(&probe.first), observers(&probe.second)), (1, 0));
        assert_eq!(probe.after(|| probe.second.swap(Pair { a: 0, b: 2 })), []);
        assert_eq!(probe.after(|| probe.first.swap(Pair { a: 1, b: 0 })), [0]);
    }

    #[test]
    fn a_part_which_reads_a_memo_runs_when_the_memo_changes() {
        let store = Store::new(Pair { a: 0, b: 0 });
        let half = Memo::new({
            let store = store.clone();
            move || store.read(2, |x| x.b / 2)
        });

        let ran = Rc::new(RefCell::new(Vec::new()));
        let _observer = Observer::effect({
            let store = store.clone();
            let ran = ran.clone();
            move || {
                let wanted = wanted();
                if wanted & 1 != 0 {
                    enter_part(0);
                    store.read(1, |_| ());
                    ran.borrow_mut().push(0u8);
                }

                if wanted & 2 != 0 {
                    enter_part(1);
                    half.get();
                    ran.borrow_mut().push(1u8);
                }
            }
        });

        let after = |next: Pair| {
            ran.borrow_mut().clear();
            store.swap(next);
            flush_sync();
            ran.borrow().clone()
        };

        assert_eq!(*ran.borrow(), [0, 1]);
        assert_eq!(after(Pair { a: 1, b: 0 }), [0]);
        assert_eq!(after(Pair { a: 1, b: 2 }), [1]);
        assert_eq!(after(Pair { a: 1, b: 3 }), []);
        assert_eq!(after(Pair { a: 2, b: 4 }), [0, 1]);
    }
}
