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
use std::rc::Rc;

use futures::FutureExt;
use futures::channel::oneshot;
use futures::future::LocalBoxFuture;

use super::ledger::{Ledger, LedgerGuard};
use super::run;
use crate::scope::Scope;

/// The kind of an operation in a [`Queue`], which says what a later
/// operation makes of an earlier one.
pub trait QueueKind: 'static {
    type Error: Clone + 'static;

    /// Whether this later operation makes the `earlier` one pointless.
    fn covers(&self, earlier: &Self) -> bool;

    /// Take the `later` operation into this one, which has not started,
    /// and say whether that was done.
    fn merge(&self, later: &Self) -> bool {
        let _ = later;
        false
    }
}

/// What a ticket still waits for once its operation's step has returned.
pub type Tail<E> = LocalBoxFuture<'static, Result<(), E>>;

type StepFuture<E> = LocalBoxFuture<'static, Result<Option<Tail<E>>, E>>;
type Step<K> = Box<dyn FnOnce(QueueCx<K>) -> StepFuture<<K as QueueKind>::Error>>;

/// How a submitted operation ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Settled<E> {
    Done,
    Failed(E),
    Cancelled,
}

/// The handle of a submitted operation, which settles once: when the
/// operation, or the one which covered it, has finished.
pub struct Ticket<E>(oneshot::Receiver<Result<(), E>>);

impl<E> Ticket<E> {
    pub async fn settle(self) -> Settled<E> {
        match self.0.await {
            Ok(Ok(())) => Settled::Done,
            Ok(Err(error)) => Settled::Failed(error),
            Err(_) => Settled::Cancelled,
        }
    }
}

struct Reply<E> {
    sender: oneshot::Sender<Result<(), E>>,
    _guard: LedgerGuard,
}

fn resolve<E: Clone>(replies: Vec<Reply<E>>, result: Result<(), E>) {
    for reply in replies {
        let _ = reply.sender.send(result.clone());
    }
}

struct Entry<K: QueueKind> {
    kind: K,
    step: Step<K>,
    replies: Vec<Reply<K::Error>>,
}

struct QueueInner<K: QueueKind> {
    entries: RefCell<VecDeque<Entry<K>>>,
    running: RefCell<Option<Rc<K>>>,
    draining: Cell<bool>,
    closed: Cell<bool>,
    ledger: Ledger,
}

impl<K: QueueKind> QueueInner<K> {
    fn close(&self) {
        self.closed.set(true);
        let entries = std::mem::take(&mut *self.entries.borrow_mut());
        drop(entries);
    }

    fn any_queued(&self, f: impl Fn(&K) -> bool) -> bool {
        self.entries.borrow().iter().any(|x| f(&x.kind))
    }

    /// Take the next operation to run, passing over each one which a later
    /// operation covers.
    fn next(&self) -> Option<Entry<K>> {
        let mut entries = self.entries.borrow_mut();
        loop {
            let mut entry = entries.pop_front()?;
            match entries.iter_mut().find(|x| x.kind.covers(&entry.kind)) {
                Some(later) => later.replies.append(&mut entry.replies),
                None => return Some(entry),
            }
        }
    }
}

async fn drain<K: QueueKind>(queue: Rc<QueueInner<K>>) {
    while let Some(entry) = queue.next() {
        let Entry {
            kind,
            step,
            replies,
        } = entry;

        let kind = Rc::new(kind);
        *queue.running.borrow_mut() = Some(kind.clone());
        let outcome = step(QueueCx {
            queue: queue.clone(),
            kind,
        })
        .await;

        *queue.running.borrow_mut() = None;
        match outcome {
            Ok(None) => resolve(replies, Ok(())),
            Ok(Some(tail)) => {
                run::spawn(async move {
                    let result = tail.await;
                    resolve(replies, result);
                });
            },
            Err(error) => resolve(replies, Err(error)),
        }
    }

    queue.draining.set(false);
}

/// Operations which run one at a time, in the order they were submitted,
/// until the scope which owns the queue is released.
///
/// Each operation has a kind, which is a [`QueueKind`]. Before an operation
/// starts, the queue asks the kinds behind it whether one of them covers it,
/// and if so the operation never runs: its [`Ticket`] settles with the one
/// which covered it.
///
/// # Examples
///
/// A queue of saves, in which a later save of the same document covers an
/// earlier one which has not started:
///
/// ```
/// use std::cell::RefCell;
/// use std::rc::Rc;
///
/// use perspective_ui::Scope;
/// use perspective_ui::task::{Queue, QueueKind, poll_tasks};
///
/// struct Save(&'static str);
///
/// impl QueueKind for Save {
///     type Error = String;
///
///     fn covers(&self, earlier: &Self) -> bool {
///         self.0 == earlier.0
///     }
/// }
///
/// let scope = Scope::new();
/// let queue = Queue::new(&scope);
/// let saved = Rc::new(RefCell::new(Vec::new()));
/// for (document, text) in [("a", "one"), ("b", "two"), ("b", "three")] {
///     let saved = saved.clone();
///     let _ticket = queue.push(Save(document), move |_| async move {
///         saved.borrow_mut().push(text);
///         Ok(None)
///     });
/// }
///
/// poll_tasks();
/// assert_eq!(*saved.borrow(), ["one", "three"]);
/// ```
pub struct Queue<K: QueueKind>(Rc<QueueInner<K>>);

impl<K: QueueKind> Clone for Queue<K> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<K: QueueKind> Queue<K> {
    /// A queue which cancels what has not started when `scope` is released.
    pub fn new(scope: &Scope) -> Self {
        let inner = Rc::new(QueueInner {
            entries: RefCell::default(),
            running: RefCell::default(),
            draining: Cell::new(false),
            closed: Cell::new(false),
            ledger: Ledger::default(),
        });

        scope.on_cleanup({
            let inner = inner.clone();
            move || inner.close()
        });

        Self(inner)
    }

    /// Submit an operation, whose `step` runs once every earlier one has
    /// finished, unless a later operation covers it first.
    pub fn push<F, Fut>(&self, kind: K, step: F) -> Ticket<K::Error>
    where
        F: FnOnce(QueueCx<K>) -> Fut + 'static,
        Fut: Future<Output = Result<Option<Tail<K::Error>>, K::Error>> + 'static,
    {
        let (sender, receiver) = oneshot::channel();
        if self.0.closed.get() {
            return Ticket(receiver);
        }

        let reply = Reply {
            sender,
            _guard: self.0.ledger.guard(),
        };

        let mut entries = self.0.entries.borrow_mut();
        match entries.back_mut() {
            Some(last) if last.kind.merge(&kind) => last.replies.push(reply),
            _ => entries.push_back(Entry {
                kind,
                step: Box::new(move |cx| step(cx).boxed_local()),
                replies: vec![reply],
            }),
        }

        drop(entries);
        if !self.0.draining.replace(true) {
            run::spawn(drain(self.0.clone()));
        }

        Ticket(receiver)
    }

    /// Resolves once the ticket of every submitted operation has settled.
    pub async fn idle(&self) {
        self.0.ledger.settle().await
    }

    /// Whether `f` holds for the kind of an operation which is running or
    /// waiting.
    pub fn any(&self, f: impl Fn(&K) -> bool) -> bool {
        let running = self.0.running.borrow().clone();
        running.is_some_and(|x| f(&x)) || self.0.any_queued(f)
    }
}

/// What a running step can ask of its queue.
pub struct QueueCx<K: QueueKind> {
    queue: Rc<QueueInner<K>>,
    kind: Rc<K>,
}

impl<K: QueueKind> Clone for QueueCx<K> {
    fn clone(&self) -> Self {
        Self {
            queue: self.queue.clone(),
            kind: self.kind.clone(),
        }
    }
}

impl<K: QueueKind> QueueCx<K> {
    /// Whether the queue still has its owner, and no operation waiting
    /// behind this one covers it.
    pub fn is_live(&self) -> bool {
        !self.queue.closed.get() && !self.any_queued(|later| later.covers(&self.kind))
    }

    /// Whether `f` holds for the kind of an operation waiting behind this
    /// one.
    pub fn any_queued(&self, f: impl Fn(&K) -> bool) -> bool {
        self.queue.any_queued(f)
    }
}
