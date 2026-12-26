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

//! The per-panel op queue: every writer of a panel's committed state is an
//! [`OpKind`] submitted here, and the queue's single drain runs them one at a
//! time in SUBMIT order.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use futures::channel::oneshot;
use futures::future::LocalBoxFuture;
use perspective_client::config::ViewConfigUpdate;
use perspective_js::utils::*;

use super::MissingTable;
use crate::config::{ViewerConfigUpdate, ViewerViewConfigUpdate};
use crate::tasks::RestoreErrors;
use crate::utils::InFlightGuard;

/// The render an op's ticket waits on after its write is finished.
pub type RenderFuture = LocalBoxFuture<'static, ApiResult<()>>;

/// An op's write, which yields the render its ticket resolves with, if any.
pub type StepFuture = LocalBoxFuture<'static, ApiResult<Option<RenderFuture>>>;
type Step = Box<dyn FnOnce(OpCtx) -> StepFuture>;

/// What a UI edit changes, which decides whether a later op supersedes it.
pub enum EditDelta {
    View(Box<ViewConfigUpdate>),
    Title,

    /// An edit of the renderer's own state, which the renderer projects.
    Renderer,
}

/// One restore call's config, and the error it was rejected with, if any.
#[derive(Default)]
pub struct RestoreCall {
    pub update: RefCell<ViewerConfigUpdate>,

    /// Whether to update the plugin even if the config changes nothing.
    pub force: bool,

    /// Whether the config replaces the plugin and column settings rather than
    /// merging into them.
    pub replaces: bool,
    rejected: RefCell<Option<ApiError>>,
}

impl From<ViewerConfigUpdate> for RestoreCall {
    fn from(update: ViewerConfigUpdate) -> Self {
        Self {
            update: RefCell::new(update),
            ..Self::default()
        }
    }
}

impl RestoreCall {
    pub fn reject(&self, error: ApiError) {
        *self.rejected.borrow_mut() = Some(error);
    }

    pub fn result(&self) -> ApiResult<()> {
        self.rejected.borrow().clone().map_or(Ok(()), Err)
    }
}

/// The calls a restore op runs, in order: its own, and each later one merged
/// into it.
pub struct RestoreIntent {
    pub calls: RefCell<Vec<Rc<RestoreCall>>>,

    /// The calls' options, and whether they can toggle the settings panel.
    pub options: (MissingTable, RestoreErrors, bool),
}

pub enum OpKind {
    /// A UI edit, which a later op may supersede unless it swaps the plugin.
    Edit {
        delta: EditDelta,
        swaps_plugin: bool,
    },

    /// A restore-family op, which a later one may merge into when it carries
    /// its `update`.
    Restore { update: Option<Rc<RestoreIntent>> },

    /// The element's global filter, broadcast to this panel.
    Overlay,

    /// A `load()`.
    Load { table_known: bool },
}

impl OpKind {
    /// Merge a `later` restore, made with the same options, into this one.
    fn merge(&self, later: &OpKind) -> bool {
        let (OpKind::Restore { update: Some(x) }, OpKind::Restore { update: Some(y) }) =
            (self, later)
        else {
            return false;
        };

        let ((missing, errors, toggles), later) = (x.options, y.options);
        let is_config = |call: &Rc<RestoreCall>| {
            let update = call.update.borrow();
            update.table.is_missing() && update.settings.is_missing()
        };

        let is_merged = (missing, errors) == (later.0, later.1)
            && (toggles == later.2 || !toggles && y.calls.borrow().iter().all(is_config));

        if is_merged {
            x.calls.borrow_mut().append(&mut y.calls.borrow_mut());
        }

        is_merged
    }

    fn writes(&self) -> Option<ViewKeys> {
        match self {
            OpKind::Edit {
                delta: EditDelta::View(update),
                swaps_plugin: false,
            } => Some(ViewKeys::of(&(**update).clone().into())),
            OpKind::Restore {
                update: Some(intent),
            } => {
                let calls = intent.calls.borrow();
                let keys = calls
                    .iter()
                    .map(|x| ViewKeys::of(&x.update.borrow().view_config));

                keys.reduce(|x, y| ViewKeys(std::array::from_fn(|i| x.0[i] || y.0[i])))
            },
            OpKind::Edit { .. }
            | OpKind::Restore { .. }
            | OpKind::Load { .. }
            | OpKind::Overlay => None,
        }
    }

    /// Whether this LATER op makes the `earlier` one pointless, as an edit is
    /// once this op overwrites every key it writes.
    fn covers(&self, earlier: &OpKind) -> bool {
        match (self, earlier) {
            (OpKind::Overlay, OpKind::Overlay) => true,
            (OpKind::Overlay, _) | (_, OpKind::Overlay) => false,
            (OpKind::Load { .. }, OpKind::Load { .. }) => true,
            (OpKind::Load { table_known }, _) => *table_known,
            (_, OpKind::Load { .. }) => false,
            (_, OpKind::Restore { .. }) => false,
            (later, earlier) => match (later.writes(), earlier.writes()) {
                (Some(later), Some(earlier)) => earlier.0.iter().zip(later.0).all(|(x, y)| !x || y),
                _ => false,
            },
        }
    }
}

/// A submitted op's handle: resolves exactly once, when the op (or, for a
/// superseded op, the op that superseded it) has finished AND rendered.
pub struct Ticket(oneshot::Receiver<ApiResult<()>>);

impl Ticket {
    /// A ticket for an op that will never run (the panel is disposed).
    pub fn settled(result: ApiResult<()>) -> Self {
        let (sender, receiver) = oneshot::channel();
        let _ = sender.send(result);
        Ticket(receiver)
    }

    pub async fn settle(self) -> ApiResult<()> {
        match self.0.await {
            Ok(result) => result,
            Err(_) => Err(ApiError::new("Cancelled")),
        }
    }
}

/// What a running step can ask of the queue.
#[derive(Clone)]
pub struct OpCtx {
    queue: std::rc::Rc<OpQueue>,
    kind_is_load: bool,
}

impl OpCtx {
    /// Whether a `load()` submitted since this op began makes its table binding
    /// pointless: a `load()` abandons for ANY later `load()`, a restore's
    /// rebind only for one already known to carry a `Table`.
    pub fn is_superseded(&self) -> bool {
        self.is_replaced() || self.kind_is_load && self.queue.has_queued_load()
    }

    /// Whether a `load()` known to carry a `Table` was submitted since this op
    /// began.
    pub fn is_replaced(&self) -> bool {
        self.queue
            .entries
            .borrow()
            .iter()
            .any(|later| matches!(later.kind, OpKind::Load { table_known: true }))
    }
}

struct Entry {
    kind: OpKind,
    step: Step,
    replies: Vec<oneshot::Sender<ApiResult<()>>>,
    guards: Vec<Pending>,
}

impl Entry {
    fn resolve(self, result: ApiResult<()>) {
        {
            let replies = self.replies;
            for reply in replies {
                let _ = reply.send(result.clone());
            }
        }
    }
}

/// One unsettled op's accounts, released together when its ticket resolves — on
/// every path (rendered, rejected, superseded, disposed): the busy indicator,
/// and the queue's own count of ops still in flight.
struct Pending {
    _busy: InFlightGuard,
    queue: std::rc::Weak<OpQueue>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(queue) = self.queue.upgrade() {
            queue.in_flight.set(queue.in_flight.get() - 1);
            if queue.in_flight.get() == 0 {
                for waiter in queue.idle_waiters.take() {
                    let _ = waiter.send(());
                }
            }
        }
    }
}

/// What happened to an entry the drain took off the queue without running.
pub enum Exit {
    Superseded,
    Rejected,
}

#[derive(Default)]
pub struct OpQueue {
    entries: RefCell<VecDeque<Entry>>,
    draining: Cell<bool>,
    load_running: Cell<bool>,

    /// Ops whose tickets have not resolved — queued, running, or committed with
    /// a detached render still to land.
    in_flight: Cell<usize>,
    idle_waiters: RefCell<Vec<oneshot::Sender<()>>>,
}

impl OpQueue {
    /// Append an op, or merge it into the last one still waiting.
    pub fn push(
        self: &std::rc::Rc<Self>,
        kind: OpKind,
        guard: InFlightGuard,
        step: impl FnOnce(OpCtx) -> StepFuture + 'static,
    ) -> (Ticket, bool) {
        let (sender, receiver) = oneshot::channel();
        self.in_flight.set(self.in_flight.get() + 1);
        let pending = Pending {
            _busy: guard,
            queue: std::rc::Rc::downgrade(self),
        };

        let mut entries = self.entries.borrow_mut();
        match entries.back_mut() {
            Some(last) if last.kind.merge(&kind) => {
                last.replies.push(sender);
                last.guards.push(pending);
            },
            _ => entries.push_back(Entry {
                kind,
                step: Box::new(step),
                replies: vec![sender],
                guards: vec![pending],
            }),
        }

        (Ticket(receiver), !self.draining.replace(true))
    }

    /// Resolves once every submitted op's ticket has — nothing queued, nothing
    /// running, no committed render still to land.
    pub async fn idle(&self) {
        while self.in_flight.get() > 0 {
            let (sender, receiver) = oneshot::channel();
            self.idle_waiters.borrow_mut().push(sender);
            let _ = receiver.await;
        }
    }

    /// Whether a `load()` is queued or running.
    pub fn has_load(&self) -> bool {
        self.load_running.get() || self.has_queued_load()
    }

    /// Whether a `load()` is queued behind the running op.
    pub fn has_queued_load(&self) -> bool {
        self.entries
            .borrow()
            .iter()
            .any(|entry| matches!(entry.kind, OpKind::Load { .. }))
    }

    /// Run every queued op, one at a time, in submit order.
    pub async fn drain(self: std::rc::Rc<Self>, on_exit: impl Fn(Exit)) {
        loop {
            let Some(mut entry) = self.entries.borrow_mut().pop_front() else {
                break;
            };

            let is_edit = matches!(entry.kind, OpKind::Edit {
                delta: EditDelta::View(_),
                ..
            });
            let superseded = {
                let mut entries = self.entries.borrow_mut();
                match entries
                    .iter_mut()
                    .find(|later| later.kind.covers(&entry.kind))
                {
                    Some(later) => {
                        later.replies.append(&mut entry.replies);
                        later.guards.append(&mut entry.guards);
                        true
                    },
                    None => false,
                }
            };

            if superseded {
                if is_edit {
                    on_exit(Exit::Superseded);
                }

                continue;
            }

            let Entry {
                kind,
                step,
                replies,
                guards,
            } = entry;

            let kind_is_load = matches!(kind, OpKind::Load { .. });
            self.load_running.set(kind_is_load);
            let outcome = step(OpCtx {
                queue: self.clone(),
                kind_is_load,
            })
            .await;

            self.load_running.set(false);
            match outcome {
                Ok(None) => {
                    let result = Ok(());
                    for reply in replies {
                        let _ = reply.send(result.clone());
                    }

                    drop(guards);
                },
                Ok(Some(render)) => ApiFuture::spawn(async move {
                    {
                        let result = render.await;
                        for reply in replies {
                            let _ = reply.send(result.clone());
                        }

                        drop(guards);
                    };
                    Ok(())
                }),
                Err(error) => {
                    if is_edit {
                        tracing::warn!("Edit rejected: {}", error);
                        on_exit(Exit::Rejected);
                    }

                    {
                        let result = Err(error);
                        for reply in replies {
                            let _ = reply.send(result.clone());
                        }

                        drop(guards);
                    };
                },
            }
        }

        self.draining.set(false);
    }

    /// Reject everything still queued — the panel is gone.
    pub fn reject_all(&self, error: ApiResult<()>) {
        let entries = std::mem::take(&mut *self.entries.borrow_mut());
        for entry in entries {
            entry.resolve(error.clone());
        }
    }
}

struct ViewKeys([bool; 11]);

impl ViewKeys {
    fn of(update: &ViewerViewConfigUpdate) -> Self {
        let ViewerViewConfigUpdate {
            group_by,
            split_by,
            columns,
            filter,
            sort,
            expressions,
            windows,
            aggregates,
            group_by_depth,
            filter_op,
            group_rollup_mode,
            split_rollup_mode,
        } = update;

        Self([
            !group_by.is_missing() || !group_rollup_mode.is_missing(),
            !split_by.is_missing(),
            !columns.is_missing(),
            !filter.is_missing(),
            !sort.is_missing(),
            !expressions.is_missing(),
            !windows.is_missing(),
            !aggregates.is_missing(),
            !group_by_depth.is_missing(),
            !filter_op.is_missing(),
            !split_rollup_mode.is_missing(),
        ])
    }
}
