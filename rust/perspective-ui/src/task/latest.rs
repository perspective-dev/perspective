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
use std::collections::VecDeque;
use std::future::Future;
use std::marker::PhantomData;
use std::rc::Rc;

use futures::channel::oneshot;

/// Proof that the bearer runs inside a locked section of a [`Latest`].
pub struct Locked {
    _private: (),
}

#[derive(Default)]
struct Lock {
    held: Cell<bool>,
    waiters: RefCell<VecDeque<oneshot::Sender<Held>>>,
}

/// The lock itself, which passes to the next waiter when dropped.
struct Held(Rc<Lock>);

impl Drop for Held {
    fn drop(&mut self) {
        loop {
            let next = self.0.waiters.borrow_mut().pop_front();
            match next {
                None => {
                    self.0.held.set(false);
                    return;
                },
                Some(waiter) if waiter.is_canceled() => {},
                Some(waiter) => {
                    let _ = waiter.send(Held(self.0.clone()));
                    return;
                },
            }
        }
    }
}

async fn acquire(lock: &Rc<Lock>) -> Held {
    if !lock.held.replace(true) {
        return Held(lock.clone());
    }

    loop {
        let (sender, receiver) = oneshot::channel();
        lock.waiters.borrow_mut().push_back(sender);
        if let Ok(held) = receiver.await {
            return held;
        }
    }
}

/// One caller's run, which later callers may wait for.
#[derive(Default)]
struct Run {
    settled: Cell<bool>,
    waiters: RefCell<Vec<oneshot::Sender<()>>>,
}

impl Run {
    async fn settled(&self) {
        if !self.settled.get() {
            let (sender, receiver) = oneshot::channel();
            self.waiters.borrow_mut().push(sender);
            let _ = receiver.await;
        }
    }
}

#[derive(Default)]
struct Slot {
    parked: RefCell<Option<Rc<Run>>>,
}

/// Frees the place of the run which waits, and releases the callers which
/// wait for that run, when dropped.
struct Settle {
    slot: Rc<Slot>,
    run: Rc<Run>,
}

impl Settle {
    fn unpark(&self) {
        let mut parked = self.slot.parked.borrow_mut();
        if parked.as_ref().is_some_and(|x| Rc::ptr_eq(x, &self.run)) {
            *parked = None;
        }
    }
}

impl Drop for Settle {
    fn drop(&mut self) {
        self.unpark();
        self.run.settled.set(true);
        let waiters = self.run.waiters.take();
        drop(waiters);
    }
}

/// A lock whose callers can share a run: at most one runs and one waits
/// to run, and every further caller waits for the one which waits.
///
/// This suits work which reads the newest state when it starts, such as a
/// redraw: a caller which arrives while a run is waiting needs no run of its
/// own, because the waiting one has not read anything yet.
///
/// # Examples
///
/// Four callers ask for a redraw. The first runs, the second runs after it,
/// and the last two wait for the second without running:
///
/// ```
/// use std::cell::Cell;
/// use std::rc::Rc;
///
/// use futures::FutureExt;
/// use futures::channel::oneshot;
/// use perspective_ui::Scope;
/// use perspective_ui::task::{Abort, Latest, poll_tasks};
///
/// let scope = Scope::new();
/// let latest: Latest = Latest::new();
/// let runs = Rc::new(Cell::new(0));
/// let (sender, receiver) = oneshot::channel::<()>();
/// let receiver = receiver.shared();
/// for _ in 0..4 {
///     let (latest, runs, receiver) = (latest.clone(), runs.clone(), receiver.clone());
///     scope.spawn(
///         Abort::Drop,
///         move |_| async move {
///             latest
///                 .run(|_| async move {
///                     runs.set(runs.get() + 1);
///                     let _ = receiver.await;
///                     Ok::<(), ()>(())
///                 })
///                 .await
///         },
///         |_| {},
///     );
/// }
///
/// poll_tasks();
/// assert_eq!(runs.get(), 1);
/// sender.send(()).unwrap();
/// poll_tasks();
/// assert_eq!(runs.get(), 2);
/// ```
pub struct Latest<G = Locked> {
    lock: Rc<Lock>,
    slot: Rc<Slot>,
    witness: PhantomData<fn() -> G>,
}

impl<G> Clone for Latest<G> {
    fn clone(&self) -> Self {
        Self {
            lock: self.lock.clone(),
            slot: self.slot.clone(),
            witness: PhantomData,
        }
    }
}

impl<G> Default for Latest<G> {
    fn default() -> Self {
        Self {
            lock: Rc::default(),
            slot: Rc::default(),
            witness: PhantomData,
        }
    }
}

impl<G: From<Locked>> Latest<G> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a locked section is running, or about to.
    pub fn is_held(&self) -> bool {
        self.lock.held.get()
    }

    /// A handle on the same lock, whose callers share runs only among
    /// themselves.
    pub fn slot(&self) -> Self {
        Self {
            lock: self.lock.clone(),
            slot: Rc::default(),
            witness: PhantomData,
        }
    }

    /// Run the future `f` makes, once no other locked section is running.
    pub async fn lock<T, F, Fut>(&self, f: F) -> T
    where
        F: FnOnce(G) -> Fut,
        Fut: Future<Output = T>,
    {
        let held = acquire(&self.lock).await;
        let out = f(G::from(Locked { _private: () })).await;
        drop(held);
        out
    }

    /// As [`Latest::lock`], unless a caller of this slot already waits to
    /// run: then wait for that run to end, and return the default.
    pub async fn run<T, E, F, Fut>(&self, f: F) -> Result<T, E>
    where
        T: Default,
        F: FnOnce(G) -> Fut,
        Fut: Future<Output = Result<T, E>>,
    {
        let parked = self.slot.parked.borrow().clone();
        if let Some(run) = parked {
            run.settled().await;
            return Ok(T::default());
        }

        let run = Rc::<Run>::default();
        *self.slot.parked.borrow_mut() = Some(run.clone());
        let settle = Settle {
            slot: self.slot.clone(),
            run,
        };

        let held = acquire(&self.lock).await;
        settle.unpark();
        let out = f(G::from(Locked { _private: () })).await;
        drop(held);
        drop(settle);
        out
    }
}
