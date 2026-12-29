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

//! The multi-panel model backing a single `<perspective-viewer>`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use futures::channel::oneshot;
use futures::future::{FutureExt, LocalBoxFuture, OptionFuture, Shared, join};
use perspective_client::config::Filter;
use perspective_client::{Client, ClientError};
use perspective_js::utils::{ApiError, ApiResult};

use crate::config::{DerivedTableConfig, TableRef, UnknownKeys, ViewerConfig};
use crate::derived::{DerivedRegistry, DerivedTable};
use crate::queries::{WorkspaceStatus, workspace_status};
use crate::renderer::Renderer;
use crate::session::{OverlayClause, Session};
use crate::tasks::WaitingRestore;
use crate::utils::{EffectLedger, InFlight, PubSub, Subscription, spawn_owned};

/// A unique identifier for a [`Panel`] within a [`Workspace`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PanelId(String);

impl PanelId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for PanelId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<String> for PanelId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for PanelId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

/// The element-level global filter state (master/detail cross-filter.
#[derive(Default)]
struct GlobalFilterSet {
    restored: Vec<Filter>,

    /// Each master's selection, every clause typed as the MASTER types its
    /// column — what decides which listeners it applies to.
    contributions: Vec<(PanelId, Vec<OverlayClause>)>,
}

impl GlobalFilterSet {
    /// The effective set: `restored`, then each contribution in order,
    /// deduped by clause equality.
    fn flatten(&self) -> Vec<Filter> {
        self.overlay().into_iter().map(|x| x.filter).collect()
    }

    /// [`Self::flatten`] with each clause's broadcaster type — untyped for the
    /// restored bucket, which has no broadcaster.
    fn overlay(&self) -> Vec<OverlayClause> {
        let mut flat: Vec<OverlayClause> = Vec::new();
        let all = self
            .restored
            .iter()
            .cloned()
            .map(OverlayClause::from)
            .chain(
                self.contributions
                    .iter()
                    .flat_map(|(_, fs)| fs.iter().cloned()),
            );

        for clause in all {
            if !flat.iter().any(|x| x.filter == clause.filter) {
                flat.push(clause);
            }
        }

        flat
    }

    /// Apply `f`, reporting whether the EFFECTIVE (flattened) set changed —
    /// internal-only moves (e.g. a clause migrating buckets) don't count, so
    /// observers re-render/re-query only on visible change.
    fn with_change(&mut self, f: impl FnOnce(&mut Self)) -> bool {
        let before = self.flatten();
        f(self);
        before != self.flatten()
    }

    /// Replace `id`'s contribution.
    fn set_contribution(&mut self, id: &PanelId, filters: Vec<impl Into<OverlayClause>>) -> bool {
        let filters = filters.into_iter().map(Into::into).collect::<Vec<_>>();
        self.with_change(|s| {
            if filters.is_empty() {
                s.contributions.retain(|(pid, _)| pid != id);
            } else {
                s.restored.clear();
                match s.contributions.iter_mut().find(|(pid, _)| pid == id) {
                    Some((_, fs)) => *fs = filters,
                    None => s.contributions.push((id.clone(), filters)),
                }
            }
        })
    }

    /// Remove the flattened-view clause at `index` from EVERY bucket.
    fn remove_clause(&mut self, index: usize) -> (bool, Vec<PanelId>) {
        let Some(clause) = self.flatten().get(index).cloned() else {
            return (false, Vec::new());
        };

        let owners = self
            .contributions
            .iter()
            .filter(|(_, fs)| fs.iter().any(|f| f.filter == clause))
            .map(|(pid, _)| pid.clone())
            .collect();

        let changed = self.with_change(|s| {
            s.restored.retain(|f| f != &clause);
            for (_, fs) in s.contributions.iter_mut() {
                fs.retain(|f| f.filter != clause);
            }

            s.contributions.retain(|(_, fs)| !fs.is_empty());
        });

        (changed, owners)
    }

    /// Drop both buckets, returning the contribution owners (for
    /// selection-state cleanup).
    fn clear(&mut self) -> (bool, Vec<PanelId>) {
        let owners = self
            .contributions
            .iter()
            .map(|(pid, _)| pid.clone())
            .collect();

        let changed = self.with_change(|s| {
            s.restored.clear();
            s.contributions.clear();
        });

        (changed, owners)
    }

    /// `restoreWorkspace`: replace everything with an unattributed set, if it
    /// differs, returning the contribution owners like [`Self::clear`].
    fn set_restored(&mut self, filters: Vec<Filter>) -> (bool, Vec<PanelId>) {
        if self.flatten() == filters {
            return (false, Vec::new());
        }

        let (_, owners) = self.clear();
        self.restored = filters;
        (true, owners)
    }
}

/// What components read of a [`Workspace`], which it writes whenever one of
/// these changes.
#[derive(Clone, Debug, Default, PartialEq, perspective_ui::Store)]
pub struct WorkspaceProps {
    /// The status of every panel and `Client`.
    pub status: WorkspaceStatus,

    /// The element-level global filters.
    pub global_filters: Vec<Filter>,

    /// Each panel's title, where it has one.
    pub titles: Vec<(PanelId, Option<String>)>,

    /// Every panel, placed or staged, in order.
    pub panel_ids: Vec<PanelId>,

    /// The active panel.
    pub active: Option<PanelId>,

    /// The panels which are masters.
    pub masters: Vec<PanelId>,

    /// How many panels are placed in the layout.
    pub placed_count: usize,

    /// Whether there is no panel and no `load()` in flight.
    pub is_empty_stage: bool,

    /// Whether a `Client` is loaded.
    pub has_clients: bool,
}

/// A single, fully-independent viewer-like unit within a [`Workspace`].
#[derive(Clone)]
pub struct Panel {
    pub id: PanelId,
    pub session: Session,
    pub renderer: Renderer,
    _subs: Rc<Vec<Subscription>>,
}

impl Panel {
    pub fn new(id: PanelId, session: Session, renderer: Renderer, subs: Vec<Subscription>) -> Self {
        Self {
            id,
            session,
            renderer,
            _subs: Rc::new(subs),
        }
    }
}

/// A placed panel's layout phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelPhase {
    Staging,
    Placed,
}

/// A [`Panel`] as registered in the placed set.
struct PanelEntry {
    panel: Panel,
    phase: PanelPhase,
    master: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum FlushState {
    #[default]
    Idle,
    Queued {
        layout: bool,
        active: bool,
        workspace: bool,
    },
}

impl FlushState {
    /// Merge newly-dirty events, where a `layout` or `active` mark implies
    /// `workspace`, returning the next state and whether a flush task must be
    /// spawned.
    fn mark(self, layout: bool, active: bool, workspace: bool) -> (Self, bool) {
        let workspace = workspace || layout || active;
        match self {
            _ if !workspace => (self, false),
            Self::Idle => (
                Self::Queued {
                    layout,
                    active,
                    workspace,
                },
                true,
            ),
            Self::Queued {
                layout: l,
                active: a,
                workspace: w,
            } => (
                Self::Queued {
                    layout: l || layout,
                    active: a || active,
                    workspace: w || workspace,
                },
                false,
            ),
        }
    }
}

/// Coalesced delivery of the element-level `layout_changed`, `active_changed`
/// and `workspace_changed` notifications, one of each per settled batch.
#[derive(Default)]
struct WorkspaceEmitter {
    state: Cell<FlushState>,
    dispatches: InFlight,
    layout_changed: Rc<PubSub<Vec<PanelId>>>,
    active_changed: Rc<PubSub<Option<PanelId>>>,
    workspace_changed: Rc<PubSub<()>>,
}

impl WorkspaceEmitter {
    fn mark(&self, layout: bool, active: bool, changed: bool, workspace: &Workspace) {
        let (next, spawn) = self.state.get().mark(layout, active, changed);
        self.state.set(next);
        if spawn {
            let guard = self.dispatches.guard();
            let workspace = workspace.clone();
            spawn_owned("workspace_event_flush", async move {
                let _guard = guard;
                workspace.effects().settle().await;
                workspace.flush_workspace_events();
                Ok(())
            });
        }
    }
}

/// A session-only join `Table` created from the workspace panel.
#[derive(Clone)]
pub struct JoinTable {
    pub client: String,
    pub left: String,
    pub right: String,
    pub table: perspective_client::Table,
}

/// One successful listing of a [`Client`]'s hosted `Table`s.
struct ListedTables {
    tables: Vec<String>,
    metadata: BTreeMap<String, perspective_client::TableMetadata>,
    server_name: Option<String>,
    server_description: Option<String>,
}

/// The last answer a [`Client`] gave for its hosted `Table` names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClientListing {
    /// The names last listed, kept through a later failure.
    pub tables: Option<Vec<String>>,

    /// The metadata of each listed `Table` which has any.
    pub metadata: BTreeMap<String, perspective_client::TableMetadata>,

    /// The server's display name, from the `Client`'s handshake.
    pub server_name: Option<String>,

    /// The server's description, from the `Client`'s handshake.
    pub server_description: Option<String>,

    /// Why the latest listing failed.
    pub error: Option<String>,
}

/// The loaded-[`Client`]s registry and the default-client designation. The
/// invariant "the default is always a registered client" holds in this one
/// impl: every default assignment registers first, and removal clears both.
#[derive(Default)]
struct ClientRegistry {
    clients: Vec<Client>,
    default: Option<Client>,
    client_registered: Rc<PubSub<Client>>,
    client_state_changed: Rc<PubSub<()>>,
    listings: BTreeMap<String, ClientListing>,
    losses: BTreeMap<String, ClientError>,
    failures: BTreeMap<String, perspective_js::utils::ApiError>,
    table_subs: Vec<(Client, u32)>,
}

impl ClientRegistry {
    /// Add `client` unless already present, returning — for a genuinely-new
    /// client — the pubsub for the caller to emit OUTSIDE its borrow, or an
    /// error when another client holds its name.
    fn register(&mut self, client: Client) -> ApiResult<Option<Rc<PubSub<Client>>>> {
        match self
            .clients
            .iter()
            .find(|c| c.get_name() == client.get_name())
        {
            Some(held) if *held == client => Ok(None),
            Some(_) => Err(ApiError::new(format!(
                "A different `Client` named \"{}\" is already loaded",
                client.get_name()
            ))),
            None => {
                self.clients.push(client);
                Ok(Some(self.client_registered.clone()))
            },
        }
    }

    /// Drop the client named `name`, clearing the default designation if it
    /// referred to it.
    fn remove(&mut self, name: &str) {
        self.clients.retain(|c| c.get_name() != name);
        self.listings.remove(name);
        self.losses.remove(name);
        self.failures.remove(name);
        if self.default.as_ref().is_some_and(|c| c.get_name() == name) {
            self.default = None;
        }
    }
}

/// The multi-panel model backing a single `<perspective-viewer>`. See the
/// module docs for the Phase 1 (single-panel) invariants.
#[derive(Clone)]
pub struct Workspace(Rc<RefCell<WorkspaceData>>);

impl PartialEq for Workspace {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

struct WorkspaceData {
    /// Panels in insertion order, each with its per-panel attributes
    /// (placement phase, master role).
    panels: Vec<PanelEntry>,

    /// The currently active/selected panel (a live panel in `panels`).
    active: Option<PanelId>,

    /// The element-level global filters.
    filters: GlobalFilterSet,
    filters_changed: Rc<PubSub<()>>,

    /// The set of hosted `Table`s changed: a client pushed a hosted-tables
    /// update (observed post-sweep), or a derived `Table` was registered or
    /// removed.
    hosted_tables_changed: Rc<PubSub<()>>,

    /// A panel's table binding changed (a rebind/pend committed, or a panel
    /// entered or left the placed set), which is the input to per-table
    /// consumer counts ([`Workspace::derived_consumers`]).
    bindings_changed: Rc<PubSub<()>>,

    /// The loaded-clients registry + default designation.
    clients: ClientRegistry,

    /// The live derived `Table`s this workspace owns.
    derived: DerivedRegistry,

    /// The session-only join `Table`s this workspace created, by name.
    joins: BTreeMap<String, JoinTable>,

    /// The first panel of a `load()` whose payload is not yet known.
    reservation: Option<Panel>,

    /// A layout tree staged by `restoreWorkspace`.
    pending_layout: Option<crate::js::Layout>,

    /// In-flight effects (public mutators + scheduled internal flows),
    /// drained by `flush()`.
    effects: EffectLedger,

    /// Resolves when the last call to take a [`Workspace::turn`] has finished.
    last_turn: Option<Shared<LocalBoxFuture<'static, ()>>>,

    /// Resolves when the last [`Workspace::hold_calls`] has been released.
    held: Option<Shared<LocalBoxFuture<'static, ()>>>,

    /// The `restoreWorkspace()` which took the last [`Workspace::turn`], if
    /// any.
    waiting_restore: Option<Rc<WaitingRestore>>,

    /// Fires on every [`PanelPhase`] transition.
    staged_changed: Rc<PubSub<()>>,

    /// Fires when a layout tree is staged for a RETAINED panel set (a
    /// `panels`-less `restoreWorkspace`), whose props-driven render would
    /// otherwise never consume it.
    layout_staged: Rc<PubSub<()>>,

    /// Panels removed from `panels` whose layout cell has not yet been
    /// reclaimed, so their engines and plugin pixels stay alive until the
    /// commit.
    closing: Vec<Panel>,

    /// The element-level "stage" error: the failure of a public call that
    /// left the element with ZERO panels (a rejected creating `restore`,
    /// `addPanel`, `restoreWorkspace`, the table-less `load` eviction), so
    /// there is no panel `Session` to hold it. Shown by the empty-state
    /// status indicator; cleared when a panel is inserted, by `resetError()`,
    /// or by dismissing it in the UI.
    stage_error: Option<perspective_js::utils::ApiError>,

    /// Fires when [`Self::stage_error`] changes.
    stage_error_changed: Rc<PubSub<()>>,

    /// Coalesced `layout_changed`/`active_changed`/`workspace_changed`
    /// delivery (see [`WorkspaceEmitter`]).
    emitter: WorkspaceEmitter,

    /// The snapshot components read.
    store: perspective_ui::Store<WorkspaceProps>,
}

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl Workspace {
    /// Create an EMPTY `Workspace`.
    pub fn new() -> Self {
        Self(Rc::new(RefCell::new(WorkspaceData {
            panels: Vec::new(),
            active: None,
            filters: GlobalFilterSet::default(),
            filters_changed: Rc::new(PubSub::default()),
            hosted_tables_changed: Rc::new(PubSub::default()),
            bindings_changed: Rc::new(PubSub::default()),
            clients: ClientRegistry::default(),
            derived: DerivedRegistry::default(),
            joins: BTreeMap::new(),
            reservation: None,
            pending_layout: None,
            effects: EffectLedger::default(),
            last_turn: None,
            held: None,
            waiting_restore: None,
            staged_changed: Rc::new(PubSub::default()),
            layout_staged: Rc::new(PubSub::default()),
            closing: Vec::new(),
            emitter: WorkspaceEmitter::default(),
            stage_error: None,
            stage_error_changed: Rc::new(PubSub::default()),
            store: Default::default(),
        })))
    }

    /// The snapshot of this workspace which components read.
    pub fn store(&self) -> perspective_ui::Store<WorkspaceProps> {
        self.0.borrow().store.clone()
    }

    /// Write this workspace's state to its store.
    pub fn publish(&self) {
        let titles = self
            .panels()
            .into_iter()
            .map(|panel| {
                let title = panel.session.get_title().filter(|x| !x.is_empty());
                (panel.id, title)
            })
            .collect();

        self.store().swap(WorkspaceProps {
            status: workspace_status(self),
            global_filters: self.global_filters(),
            titles,
            panel_ids: self.panel_ids(),
            active: self.active_id(),
            masters: self.masters(),
            placed_count: self.placed_count(),
            is_empty_stage: self.is_empty_stage(),
            has_clients: !self.clients().is_empty(),
        });
    }

    /// Write this workspace's state to its store and run `announce`, drawn
    /// as one change.
    pub fn published(&self, announce: impl FnOnce()) {
        perspective_ui::batch(|| {
            self.publish();
            announce();
        })
    }

    /// Whether the element is an EMPTY STAGE: zero panels (placed or
    /// staged) and no pending `load()` reservation. A reservation means a
    /// `load()` is in flight, which is a loading state, not an empty one.
    pub fn is_empty_stage(&self) -> bool {
        let data = self.0.borrow();
        data.panels.is_empty() && data.reservation.is_none()
    }

    /// The element-level stage error, if any (see
    /// [`WorkspaceData::stage_error`]).
    pub fn stage_error(&self) -> Option<perspective_js::utils::ApiError> {
        self.0.borrow().stage_error.clone()
    }

    /// Fires when the stage error is set or cleared.
    pub fn stage_error_changed(&self) -> Rc<PubSub<()>> {
        self.0.borrow().stage_error_changed.clone()
    }

    /// Set (or, with `None`, clear) the stage error, notifying
    /// [`Self::stage_error_changed`] when the value actually changes.
    pub fn set_stage_error(&self, error: Option<perspective_js::utils::ApiError>) {
        let pubsub = {
            let mut data = self.0.borrow_mut();
            let changed = match (&data.stage_error, &error) {
                (None, None) => false,
                (Some(a), Some(b)) => a.to_string() != b.to_string(),
                _ => true,
            };

            data.stage_error = error;
            changed.then(|| data.stage_error_changed.clone())
        };

        if let Some(pubsub) = pubsub {
            self.published(|| pubsub.emit(()));
        }
    }

    /// Record `result`'s error as the stage error when the call left the
    /// element an empty stage, so a failure with no panel to show it on is
    /// still visible. Cancellations (`View not found`) are ignored. Returns
    /// `result` unchanged.
    pub fn surface_stage_error<T>(
        &self,
        result: perspective_js::utils::ApiResult<T>,
    ) -> perspective_js::utils::ApiResult<T> {
        use perspective_js::utils::*;
        if let Err(e) = &result
            && self.is_empty_stage()
            && Err::<(), _>(e.clone()).ignore_view_delete().is_err()
        {
            self.set_stage_error(Some(e.clone()));
        }

        result
    }

    /// The element's in-flight effect ledger (see [`EffectLedger`]).
    pub fn effects(&self) -> EffectLedger {
        self.0.borrow().effects.clone()
    }

    pub fn layout_changed(&self) -> Rc<PubSub<Vec<PanelId>>> {
        self.0.borrow().emitter.layout_changed.clone()
    }

    pub fn active_changed(&self) -> Rc<PubSub<Option<PanelId>>> {
        self.0.borrow().emitter.active_changed.clone()
    }

    /// Fires once per settled batch of changes to anything `saveWorkspace()`
    /// reflects.
    pub fn workspace_changed(&self) -> Rc<PubSub<()>> {
        self.0.borrow().emitter.workspace_changed.clone()
    }

    /// Mark the layout geometry changed, for a change no [`Workspace`]
    /// mutator sees (a user's gesture in `<regular-layout>`).
    pub fn mark_layout(&self) {
        self.0.borrow().emitter.mark(true, false, true, self);
    }

    /// Mark a change `saveWorkspace()` reflects that is neither the panel set,
    /// the geometry nor the active panel.
    pub fn mark_workspace(&self) {
        self.0.borrow().emitter.mark(false, false, true, self);
    }

    /// Resolve once every queued workspace event has been emitted.
    pub async fn settle_dispatches(&self) {
        let dispatches = self.0.borrow().emitter.dispatches.clone();
        dispatches.settle().await;
    }

    /// Deliver whatever the queued flush recorded, outside any borrow — the
    /// body of the task [`WorkspaceEmitter::mark`] spawns.
    fn flush_workspace_events(&self) {
        let (state, panels, active_id, layout_pubsub, active_pubsub, workspace_pubsub) = {
            let data = self.0.borrow();
            (
                data.emitter.state.replace(FlushState::Idle),
                data.panels
                    .iter()
                    .map(|p| p.panel.id.clone())
                    .collect::<Vec<_>>(),
                data.active.clone(),
                data.emitter.layout_changed.clone(),
                data.emitter.active_changed.clone(),
                data.emitter.workspace_changed.clone(),
            )
        };

        if let FlushState::Queued {
            layout,
            active,
            workspace,
        } = state
        {
            if layout {
                layout_pubsub.emit(panels);
            }

            if active {
                active_pubsub.emit(active_id);
            }

            if workspace {
                workspace_pubsub.emit(());
            }
        }
    }

    /// Stage a layout tree for `MainPanel` to apply at its next `rendered`
    /// pass (see [`WorkspaceData::pending_layout`]).
    pub fn set_pending_layout(&self, layout: crate::js::Layout) {
        self.0.borrow_mut().pending_layout = Some(layout);
        self.mark_layout();
    }

    /// The staged layout tree, if any, without consuming it.
    pub fn pending_layout(&self) -> Option<crate::js::Layout> {
        self.0.borrow().pending_layout.clone()
    }

    /// Take (consume) the staged layout tree, if any.
    pub fn take_pending_layout(&self) -> Option<crate::js::Layout> {
        self.0.borrow_mut().pending_layout.take()
    }

    /// The `restoreWorkspace()` a call made now would directly follow, if any.
    pub fn waiting_restore(&self) -> Option<Rc<WaitingRestore>> {
        self.0.borrow().waiting_restore.clone()
    }

    /// Let the calls made after `restore`, which has just taken its turn, join
    /// it.
    pub fn set_waiting_restore(&self, restore: Rc<WaitingRestore>) {
        self.0.borrow_mut().waiting_restore = Some(restore);
    }

    /// Make every later [`Self::turn`] wait until the result is dropped, when
    /// they resume together in call order.
    pub fn hold_calls(&self) -> oneshot::Sender<()> {
        let (hold, released) = oneshot::channel();
        let released = released.map(|_| ()).boxed_local().shared();
        self.0.borrow_mut().held = Some(released);
        hold
    }

    /// Wait for the unfinished calls holding a turn, then hold one until the
    /// result is dropped if this call `blocks` later ones or had to wait for
    /// one.
    pub fn turn(&self, blocks: bool) -> impl Future<Output = impl Sized + use<>> + use<> {
        let effect = self.effects().guard();
        let data = &mut *self.0.borrow_mut();
        data.waiting_restore = None;
        let held = data.held.clone();
        let last = &mut data.last_turn;
        let earlier = last.take().filter(|x| x.clone().now_or_never().is_none());
        let turn = (blocks || earlier.is_some()).then(|| {
            let (turn, finished) = oneshot::channel::<()>();
            let finished = join(OptionFuture::from(earlier.clone()), finished);
            *last = Some(finished.map(|_| ()).boxed_local().shared());
            turn
        });

        async move {
            OptionFuture::from(held).await;
            OptionFuture::from(earlier).await;
            (turn, effect)
        }
    }

    /// A handle to the `staged_changed` PubSub (see
    /// [`WorkspaceData::staged_changed`]).
    pub fn staged_changed(&self) -> Rc<PubSub<()>> {
        self.0.borrow().staged_changed.clone()
    }

    /// A handle to the `layout_staged` PubSub (see
    /// [`WorkspaceData::layout_staged`]).
    pub fn layout_staged(&self) -> Rc<PubSub<()>> {
        self.0.borrow().layout_staged.clone()
    }

    /// Promote a staged panel toward layout insertion, returning whether it
    /// was still staged — restore completion and the staging deadline RACE
    /// to promote, and only the winner proceeds. Emits `staged_changed` —
    /// outside the borrow — iff the phase changed.
    pub fn promote(&self, id: &PanelId) -> bool {
        let out = self.promote_unpublished(id);
        self.publish();
        out
    }

    fn promote_unpublished(&self, id: &PanelId) -> bool {
        let (promoted, pubsub) = {
            let mut data = self.0.borrow_mut();
            let promoted = data
                .panels
                .iter_mut()
                .find(|p| &p.panel.id == id)
                .map(|entry| {
                    matches!(
                        std::mem::replace(&mut entry.phase, PanelPhase::Placed),
                        PanelPhase::Staging
                    )
                })
                .unwrap_or(false);

            (promoted, data.staged_changed.clone())
        };

        if promoted {
            pubsub.emit(());
        }

        promoted
    }

    /// Whether `id` is a staged (created, not yet layout-inserted) panel.
    pub fn is_staged(&self, id: &PanelId) -> bool {
        self.0
            .borrow()
            .panels
            .iter()
            .any(|p| &p.panel.id == id && p.phase == PanelPhase::Staging)
    }

    /// The EFFECTIVE element-level global filters (master/detail
    /// cross-filter): the restored bucket then each master's contribution,
    /// deduped, as a snapshot clone.
    pub fn global_filters(&self) -> Vec<Filter> {
        self.0.borrow().filters.flatten()
    }

    /// [`Self::global_filters`] as broadcast to the panels: each clause with
    /// the type its column has in the master that selected it.
    pub fn overlay(&self) -> Vec<OverlayClause> {
        self.0.borrow().filters.overlay()
    }

    /// A handle to the `filters_changed` PubSub (fires after any change to the
    /// global filter set).
    pub fn filters_changed(&self) -> Rc<PubSub<()>> {
        self.0.borrow().filters_changed.clone()
    }

    pub fn hosted_tables_changed(&self) -> Rc<PubSub<()>> {
        self.0.borrow().hosted_tables_changed.clone()
    }

    pub fn bindings_changed(&self) -> Rc<PubSub<()>> {
        self.0.borrow().bindings_changed.clone()
    }

    /// Run `f` against the filter set inside the borrow, then emit
    /// `filters_changed` — outside it — iff the effective set changed.
    /// Returns `f`'s auxiliary payload.
    fn mutate_filters<T>(&self, f: impl FnOnce(&mut GlobalFilterSet) -> (bool, T)) -> T {
        let (changed, payload, pubsub) = {
            let mut data = self.0.borrow_mut();
            let (changed, payload) = f(&mut data.filters);
            (changed, payload, data.filters_changed.clone())
        };

        if changed {
            self.published(|| pubsub.emit(()));
            self.mark_workspace();
        }

        payload
    }

    /// Replace the global filter set, returning the masters whose selections it
    /// drops.
    pub fn set_global_filters(&self, filters: Vec<Filter>) -> Vec<PanelId> {
        self.mutate_filters(|s| s.set_restored(filters))
    }

    /// Replace master `id`'s contribution with a new selection (empty =
    /// deselect). See [`GlobalFilterSet::set_contribution`].
    pub fn set_contribution(&self, id: &PanelId, filters: Vec<OverlayClause>) {
        self.mutate_filters(|s| (s.set_contribution(id, filters), ()));
    }

    /// Drop master `id`'s contribution (deselect / demote / close).
    pub fn clear_contribution(&self, id: &PanelId) {
        self.mutate_filters(|s| (s.set_contribution(id, Vec::<OverlayClause>::new()), ()));
    }

    /// Remove the effective-set clause at `index`.
    pub fn remove_global_filter(&self, index: usize) -> Vec<PanelId> {
        self.mutate_filters(|s| s.remove_clause(index))
    }

    /// Drop the entire global filter set (the `GlobalFilterBar` "Clear" /
    /// element `reset()`).
    pub fn clear_global_filters(&self) -> Vec<PanelId> {
        self.mutate_filters(GlobalFilterSet::clear)
    }

    /// The master (filter-source) panel ids.
    pub fn masters(&self) -> Vec<PanelId> {
        let mut masters: Vec<_> = self
            .0
            .borrow()
            .panels
            .iter()
            .filter(|p| p.master)
            .map(|p| p.panel.id.clone())
            .collect();

        masters.sort();
        masters
    }

    /// Replace the master role set — the `restoreWorkspace` entry point
    /// (ids already remapped to the fresh panel ids). Ids naming no panel are
    /// dropped (the caller has already warned on them).
    pub fn set_masters(&self, ids: Vec<PanelId>) {
        self.set_masters_unpublished(ids);
        self.publish();
    }

    fn set_masters_unpublished(&self, ids: Vec<PanelId>) {
        let changed = {
            let mut data = self.0.borrow_mut();
            let mut changed = false;
            for entry in data.panels.iter_mut() {
                let master = ids.contains(&entry.panel.id);
                changed |= entry.master != master;
                entry.master = master;
                entry.panel.renderer.set_broadcast(master);
            }

            changed
        };

        if changed {
            self.mark_workspace();
        }
    }

    /// Whether `id` is a master (filter-source) panel.
    pub fn is_master(&self, id: &PanelId) -> bool {
        self.0
            .borrow()
            .panels
            .iter()
            .any(|p| &p.panel.id == id && p.master)
    }

    /// Toggle `id`'s master/detail role, returning the new state (`true` =
    /// master). `false` (no role) if `id` names no panel.
    pub fn toggle_master(&self, id: &PanelId) -> bool {
        let out = self.toggle_master_unpublished(id);
        self.publish();
        out
    }

    fn toggle_master_unpublished(&self, id: &PanelId) -> bool {
        let toggled = {
            let mut data = self.0.borrow_mut();
            data.panels
                .iter_mut()
                .find(|p| &p.panel.id == id)
                .map(|entry| {
                    entry.master = !entry.master;
                    entry.panel.renderer.set_broadcast(entry.master);
                    entry.master
                })
        };

        if toggled.is_some() {
            self.mark_workspace();
        }

        toggled.unwrap_or(false)
    }

    /// Generate a fresh [`PanelId`] named for `table` (`name`, `name-2`, …),
    /// or `untitled-{n}` without one, skipping any id a placed, staged,
    /// reserved or closing panel holds.
    pub fn generate_id(&self, table: Option<&str>) -> PanelId {
        let data = self.0.borrow();
        let taken = |id: &str| {
            data.panels.iter().any(|p| p.panel.id.as_str() == id)
                || data.closing.iter().any(|p| p.id.as_str() == id)
                || data.reservation.iter().any(|p| p.id.as_str() == id)
        };

        let mut candidates: Box<dyn Iterator<Item = String>> = match table
            .filter(|name| !name.is_empty())
        {
            Some(name) => Box::new(
                std::iter::once(name.to_owned()).chain((2..).map(move |n| format!("{name}-{n}"))),
            ),
            None => Box::new((1..).map(|n| format!("untitled-{n}"))),
        };

        candidates
            .find(|id| !taken(id))
            .map(PanelId)
            .expect("unbounded candidates")
    }

    /// The id of the active panel, or `None` with zero panels.
    pub fn active_id(&self) -> Option<PanelId> {
        self.0.borrow().active.clone()
    }

    /// The active [`Panel`] (clone; shares engine state), or `None` with zero
    /// panels.
    pub fn active_panel(&self) -> Option<Panel> {
        let data = self.0.borrow();
        let active = data.active.as_ref()?;
        data.panels
            .iter()
            .find(|p| &p.panel.id == active)
            .map(|p| p.panel.clone())
    }

    /// The active panel's [`Session`], or `None` with zero panels.
    pub fn active_session(&self) -> Option<Session> {
        self.active_panel().map(|p| p.session)
    }

    /// The active panel's [`Renderer`], or `None` with zero panels.
    pub fn active_renderer(&self) -> Option<Renderer> {
        self.active_panel().map(|p| p.renderer)
    }

    /// Look up a [`Panel`] by id.
    pub fn panel(&self, id: &PanelId) -> Option<Panel> {
        self.0
            .borrow()
            .panels
            .iter()
            .find(|p| &p.panel.id == id)
            .map(|p| p.panel.clone())
    }

    /// Resolve a panel by id, or the active panel when `id` is `None` — the
    /// shape the public `*Panel(name?)` delegating methods will use.
    pub fn panel_or_active(&self, id: Option<&PanelId>) -> Option<Panel> {
        match id {
            Some(id) => self.panel(id),
            None => self.active_panel(),
        }
    }

    /// Snapshot of all [`Panel`]s, in insertion order — the canonical
    /// fan-out source (fan-outs collect per-panel results; they never
    /// sequential-abort on one panel's error).
    pub fn panels(&self) -> Vec<Panel> {
        self.0
            .borrow()
            .panels
            .iter()
            .map(|p| p.panel.clone())
            .collect()
    }

    /// The number of PLACED panels (panels minus staged) — the single
    /// source for panel-count chrome (`single`/`multi`, closable,
    /// draggable, `only-child`).
    pub fn placed_count(&self) -> usize {
        self.0
            .borrow()
            .panels
            .iter()
            .filter(|p| p.phase == PanelPhase::Placed)
            .count()
    }

    /// All panel ids, in insertion order.
    pub fn panel_ids(&self) -> Vec<PanelId> {
        self.0
            .borrow()
            .panels
            .iter()
            .map(|p| p.panel.id.clone())
            .collect()
    }

    /// The number of panels (may be `0` — an empty stage).
    pub fn len(&self) -> usize {
        self.0.borrow().panels.len()
    }

    /// Whether the element has zero panels.
    pub fn is_empty(&self) -> bool {
        self.0.borrow().panels.is_empty()
    }

    /// Append a [`Panel`] at `phase`. When the element had zero panels, the
    /// inserted panel becomes the active one (there is no other candidate).
    /// A [`PanelPhase::Staging`] insert emits `staged_changed` — outside the
    /// borrow — so the phase and its announcement are one operation.
    pub fn insert_panel(&self, panel: Panel, phase: PanelPhase) {
        let staged_pubsub = {
            let mut data = self.0.borrow_mut();
            let activated = if data.active.is_none() {
                data.active = Some(panel.id.clone());
                true
            } else {
                false
            };

            panel
                .renderer
                .set_active_flag(data.active.as_ref() == Some(&panel.id));
            data.panels.push(PanelEntry {
                panel,
                phase,
                master: false,
            });

            Self::sync_solo_flags(&data);
            data.emitter.mark(true, activated, false, self);
            (phase == PanelPhase::Staging).then(|| data.staged_changed.clone())
        };

        self.published(|| {
            if let Some(pubsub) = staged_pubsub {
                pubsub.emit(());
            }

            // A panel now exists to carry its own errors.
            self.set_stage_error(None);
            self.bindings_changed().emit(());
        });
    }

    /// Hold `panel`, the first of a `load()` which has the current
    /// [`Self::turn`], out of the placed set until its payload is known.
    pub fn reserve_panel(&self, panel: Panel) {
        self.reserve_panel_unpublished(panel);
        self.publish();
    }

    fn reserve_panel_unpublished(&self, panel: Panel) {
        self.0.borrow_mut().reservation = Some(panel);
    }

    /// The reserved panel, if any.
    pub fn reserved_panel(&self) -> Option<Panel> {
        self.0.borrow().reservation.clone()
    }

    /// Take the reserved panel WITHOUT placing it.
    pub fn take_reserved(&self) -> Option<Panel> {
        let out = self.take_reserved_unpublished();
        self.publish();
        out
    }

    fn take_reserved_unpublished(&self) -> Option<Panel> {
        self.0.borrow_mut().reservation.take()
    }

    /// Sync every panel renderer's solo (lone-panel) flag with the current
    /// panel count — called from each count-changing mutation site (data
    /// only; the `single`/`multi` CSS classes land inside each panel's next
    /// locked plugin dispatch — see `Renderer::stamp_active`).
    fn sync_solo_flags(data: &WorkspaceData) {
        let is_solo = data.panels.len() == 1;
        for entry in data.panels.iter() {
            entry.panel.renderer.set_solo_flag(is_solo);
        }
    }

    /// Remove a [`Panel`] by id, returning it if present. The entry's
    /// attributes (phase, master role) leave with it structurally; its
    /// global-filter contribution is dropped here, so neither can outlive
    /// the panel on ANY removal path (close, `restoreWorkspace`'s batch
    /// replacement).
    pub fn remove_panel(&self, id: &PanelId) -> Option<Panel> {
        let (removed, changed, filters_pubsub, was_staged, staged_pubsub) = {
            let mut data = self.0.borrow_mut();
            let changed = data
                .filters
                .set_contribution(id, Vec::<OverlayClause>::new());
            let (removed, was_staged) = match data.panels.iter().position(|p| &p.panel.id == id) {
                Some(idx) => {
                    let entry = data.panels.remove(idx);
                    (Some(entry.panel), entry.phase == PanelPhase::Staging)
                },
                None => (None, false),
            };

            let deactivated = data.active.as_ref() == Some(id);
            if deactivated {
                data.active = None;
            }

            Self::sync_solo_flags(&data);
            data.emitter
                .mark(removed.is_some(), deactivated, false, self);
            (
                removed,
                changed,
                data.filters_changed.clone(),
                was_staged,
                data.staged_changed.clone(),
            )
        };

        self.published(|| {
            if changed {
                filters_pubsub.emit(());
            }

            if was_staged {
                staged_pubsub.emit(());
            }

            if removed.is_some() {
                self.bindings_changed().emit(());
            }
        });

        removed
    }

    /// Park a panel just removed by [`Self::remove_panel`] until its layout
    /// cell is reclaimed (see [`WorkspaceData::closing`]).
    pub fn stash_closing(&self, panel: Panel) {
        self.0.borrow_mut().closing.push(panel);
    }

    /// A parked closing panel by id (clone; shares engine state).
    pub fn closing_panel(&self, id: &PanelId) -> Option<Panel> {
        self.0
            .borrow()
            .closing
            .iter()
            .find(|p| &p.id == id)
            .cloned()
    }

    /// Un-park a closing panel for disposal, once its cell is gone.
    pub fn take_closing(&self, id: &PanelId) -> Option<Panel> {
        let mut data = self.0.borrow_mut();
        let idx = data.closing.iter().position(|p| &p.id == id)?;
        Some(data.closing.remove(idx))
    }

    /// Un-park EVERY closing panel — element teardown must dispose them
    /// too, or their `View`/plugin would leak.
    pub fn take_all_closing(&self) -> Vec<Panel> {
        std::mem::take(&mut self.0.borrow_mut().closing)
    }

    /// Set the active panel. Returns `false` (no-op) if `id` is not a known
    /// panel.
    pub fn set_active(&self, id: PanelId) -> bool {
        let out = self.set_active_unpublished(id);
        self.publish();
        out
    }

    fn set_active_unpublished(&self, id: PanelId) -> bool {
        let mut data = self.0.borrow_mut();
        if data.panels.iter().any(|p| p.panel.id == id) {
            let changed = data.active.as_ref() != Some(&id);
            data.active = Some(id);
            for entry in data.panels.iter() {
                entry
                    .panel
                    .renderer
                    .set_active_flag(data.active.as_ref() == Some(&entry.panel.id));
            }

            data.emitter.mark(false, changed, false, self);
            true
        } else {
            false
        }
    }

    /// The default [`Client`], if one has been loaded.
    pub fn default_client(&self) -> Option<Client> {
        self.0.borrow().clients.default.clone()
    }

    /// The active panel's bound [`Client`], if any — the default target of a
    /// no-argument `eject()`.
    pub fn active_client(&self) -> Option<Client> {
        self.active_panel().and_then(|p| p.session.get_client())
    }

    /// The ids of every panel whose session is bound to the [`Client`] named
    /// `name` (client names are unique per viewer), in insertion order.
    pub fn panels_for_client(&self, name: &str) -> Vec<PanelId> {
        self.0
            .borrow()
            .panels
            .iter()
            .filter(|p| {
                p.panel
                    .session
                    .get_client()
                    .is_some_and(|c| c.get_name() == name)
            })
            .map(|p| p.panel.id.clone())
            .collect()
    }

    /// Drop the [`Client`] named `name` from the loaded-clients registry, and
    /// clear the default-client designation if it referred to this client.
    /// Callers must have already removed every panel bound to it (see
    /// [`Workspace::panels_for_client`]) — `clients()` unions in live panel
    /// sessions, so a lingering panel would resurrect it.
    pub fn remove_client(&self, name: &str) {
        self.remove_client_unpublished(name);
        self.publish();
    }

    fn remove_client_unpublished(&self, name: &str) {
        self.0.borrow_mut().clients.remove(name);
    }

    /// Record the default [`Client`] if not already set (first-wins, matching
    /// the "first `Client` passed to `load()` is the default" rule). Always
    /// registers the client (see [`Workspace::register_client`]) — first-wins
    /// applies only to the *default* designation, which is assigned BEFORE
    /// the registration event fires, so listeners observe both together.
    /// Fails when another loaded client holds the name.
    pub fn set_default_client(&self, client: Client) -> ApiResult<()> {
        let pubsub = {
            let mut data = self.0.borrow_mut();
            let pubsub = data.clients.register(client.clone())?;
            if data.clients.default.is_none() {
                data.clients.default = Some(client.clone());
            }

            pubsub
        };

        if let Some(pubsub) = pubsub {
            self.published(|| pubsub.emit(client));
        }

        Ok(())
    }

    /// Add a [`Client`] to the loaded-clients registry unless already present,
    /// failing when another client holds its name. Emits `client_registered` —
    /// outside the borrow — for a genuinely-new client.
    pub fn register_client(&self, client: Client) -> ApiResult<()> {
        let pubsub = self.0.borrow_mut().clients.register(client.clone())?;
        if let Some(pubsub) = pubsub {
            self.published(|| pubsub.emit(client));
        }

        Ok(())
    }

    /// A handle to the `client_registered` PubSub (see [`ClientRegistry`]).
    pub fn client_registered(&self) -> Rc<PubSub<Client>> {
        self.0.borrow().clients.client_registered.clone()
    }

    /// All loaded [`Client`]s: the registry, unioned with every panel
    /// session's bound client (belt-and-braces for any binding path that
    /// bypasses registration), deduped by name in registration order.
    pub fn clients(&self) -> Vec<Client> {
        let data = self.0.borrow();
        let mut clients = data.clients.clients.clone();
        for entry in &data.panels {
            if let Some(client) = entry.panel.session.get_client()
                && !clients.iter().any(|c| c.get_name() == client.get_name())
            {
                clients.push(client);
            }
        }

        clients
    }

    /// The loaded [`Client`] named `name`.
    pub fn client(&self, name: &str) -> Option<Client> {
        self.clients().into_iter().find(|c| c.get_name() == name)
    }

    /// A handle to the PubSub emitted when a loaded [`Client`]'s connection
    /// is lost or recovered.
    pub fn client_state_changed(&self) -> Rc<PubSub<()>> {
        self.0.borrow().clients.client_state_changed.clone()
    }

    /// The error of the connection loss of the [`Client`] named `name` which
    /// the viewer has not yet recovered from.
    pub fn client_loss(&self, name: &str) -> Option<ClientError> {
        self.0.borrow().clients.losses.get(name).cloned()
    }

    /// Record that `client`'s connection was lost, superseding any earlier
    /// reconnect failure.
    pub fn record_client_loss(&self, client: &Client, error: ClientError) {
        let mut data = self.0.borrow_mut();
        data.clients.failures.remove(client.get_name());
        data.clients
            .losses
            .insert(client.get_name().to_owned(), error);
    }

    /// The error of the last reconnect of the [`Client`] named `name`, if it
    /// failed.
    pub fn client_failure(&self, name: &str) -> Option<perspective_js::utils::ApiError> {
        self.0.borrow().clients.failures.get(name).cloned()
    }

    /// Record the outcome of a reconnect of the [`Client`] named `name`.
    pub fn set_client_failure(&self, name: &str, failure: Option<perspective_js::utils::ApiError>) {
        let pubsub = {
            let mut data = self.0.borrow_mut();
            match failure {
                Some(error) => data.clients.failures.insert(name.to_owned(), error),
                None => data.clients.failures.remove(name),
            };

            data.clients.client_state_changed.clone()
        };

        self.published(|| pubsub.emit(()));
    }

    /// Record that the viewer recovered from `client`'s connection loss.
    pub fn clear_client_loss(&self, client: &Client) {
        self.0.borrow_mut().clients.losses.remove(client.get_name());
    }

    /// The last hosted-table listing recorded for the [`Client`] named
    /// `name`.
    pub fn client_listing(&self, name: &str) -> ClientListing {
        self.0
            .borrow()
            .clients
            .listings
            .get(name)
            .cloned()
            .unwrap_or_default()
    }

    /// The listed `Table` names of every open [`Client`], in registration
    /// order.
    pub fn open_hosted_tables(&self) -> Vec<(String, Vec<String>)> {
        self.open_clients()
            .into_iter()
            .map(|client| {
                let name = client.get_name().to_owned();
                let tables = self.client_listing(&name).tables.unwrap_or_default();
                (name, tables)
            })
            .collect()
    }

    fn record_listing(&self, name: &str, result: Result<ListedTables, String>) {
        let is_changed = {
            let mut data = self.0.borrow_mut();
            let listing = data.clients.listings.entry(name.to_owned()).or_default();
            let next = match result {
                Ok(ListedTables {
                    mut tables,
                    metadata,
                    server_name,
                    server_description,
                }) => {
                    tables.sort_unstable();
                    ClientListing {
                        tables: Some(tables),
                        metadata,
                        server_name,
                        server_description,
                        error: None,
                    }
                },
                Err(error) => ClientListing {
                    error: Some(error),
                    ..listing.clone()
                },
            };

            let is_changed = *listing != next;
            *listing = next;
            is_changed
        };

        if is_changed {
            self.hosted_tables_changed().emit(());
        }
    }

    /// Ask `client` for its hosted `Table` names and record the answer.
    pub async fn list_tables(&self, client: &Client) -> Option<Vec<String>> {
        let result = match client.get_hosted_table_names().await {
            Ok(tables) => match client.get_hosted_table_metadata().await {
                Ok(metadata) => Ok(ListedTables {
                    tables,
                    metadata: metadata.into_iter().collect(),
                    server_name: client.get_server_name().await.ok().flatten(),
                    server_description: client
                        .get_server_metadata()
                        .await
                        .ok()
                        .and_then(|x| x.description),
                }),
                Err(err) => Err(err),
            },
            Err(err) => Err(err),
        };

        let tables = result.as_ref().ok().map(|x| x.tables.clone());
        self.record_listing(client.get_name(), result.map_err(|x| x.to_string()));
        tables
    }

    /// The loaded [`Client`]s whose connection is open, in registration
    /// order.
    pub fn open_clients(&self) -> Vec<Client> {
        self.clients()
            .into_iter()
            .filter(|client| client.connection().is_open())
            .collect()
    }

    /// Every `Table` name hosted by an open [`Client`], asking each in turn.
    pub async fn probe_table_names(&self) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        for client in self.open_clients() {
            names.extend(self.list_tables(&client).await.into_iter().flatten());
        }

        names
    }

    /// Record `client`'s hosted-tables subscription `id`, replacing an
    /// earlier one for the same client.
    pub fn set_table_sub(&self, client: Client, id: u32) {
        let mut data = self.0.borrow_mut();
        data.clients
            .table_subs
            .retain(|(c, _)| c.get_name() != client.get_name());

        data.clients.table_subs.push((client, id));
    }

    /// Take every hosted-tables subscription, for removal at `delete()`.
    pub fn take_table_subs(&self) -> Vec<(Client, u32)> {
        std::mem::take(&mut self.0.borrow_mut().clients.table_subs)
    }

    /// The names of the registered [`Client`]s whose last listing includes
    /// `table_name`, in registration order.
    pub fn hosts_of(&self, table_name: &str) -> Vec<String> {
        self.clients()
            .iter()
            .map(|client| client.get_name().to_owned())
            .filter(|name| {
                self.client_listing(name)
                    .tables
                    .is_some_and(|tables| tables.iter().any(|x| x == table_name))
            })
            .collect()
    }

    /// Whether more than one registered [`Client`] lists `table_name`, so a
    /// config naming it must also name its `client`.
    pub fn is_ambiguous(&self, table_name: &str) -> bool {
        self.hosts_of(table_name).len() > 1
    }

    /// Reject `name` for a `Table` the viewer creates when any registered
    /// [`Client`] already lists it, since derived and join names are unique
    /// across clients.
    pub fn ensure_unhosted(&self, name: &str) -> Result<(), String> {
        match self.hosts_of(name).first() {
            Some(client) => Err(format!(
                "`Table` \"{name}\" is already hosted by client \"{client}\""
            )),
            None => Ok(()),
        }
    }

    /// `client` when it names a registered [`Client`], warning and returning
    /// `None` (resolve `table_name` by name) when it does not.
    pub fn registered_client(&self, client: Option<&str>, table_name: &str) -> Option<String> {
        let client = client?;
        if self.clients().iter().any(|x| x.get_name() == client) {
            Some(client.to_owned())
        } else {
            tracing::warn!(
                "`client` \"{client}\" is not loaded, resolving `Table` \"{table_name}\" by name"
            );

            None
        }
    }

    /// Resolve which loaded [`Client`] a panel should bind to serve the `Table`
    /// named `table_name` on the `client` named, if any, given its `current`
    /// binding (if any).
    pub async fn resolve_client_for_table(
        &self,
        table_name: &str,
        client: Option<&str>,
        current: Option<&Client>,
    ) -> Option<Client> {
        let clients = self.clients();
        let rebind = |client: Client| {
            (current.map(|c| c.get_name()) != Some(client.get_name())).then_some(client)
        };

        if let Some(client) = self.registered_client(client, table_name) {
            return clients
                .into_iter()
                .find(|x| x.get_name() == client)
                .and_then(rebind);
        }

        // A single bound client is already correct — no probe, no rebind.
        if current.is_some() && clients.len() <= 1 {
            return None;
        }

        let mut host = None;
        for client in self.open_clients() {
            if let Some(names) = self.list_tables(&client).await
                && names.iter().any(|n| n.as_str() == table_name)
            {
                host = Some(client);
                break;
            }
        }

        if let Some(host) = &host
            && self.is_ambiguous(table_name)
        {
            let hosts = self.hosts_of(table_name).join("\", \"");
            tracing::warn!(
                "`Table` \"{table_name}\" is hosted by clients \"{hosts}\", using \"{}\"; pass \
                 `client` to choose one",
                host.get_name()
            );
        }

        match host {
            Some(host) => rebind(host),
            // No host: seed an unbound session with the default client; leave a
            // bound session as-is.
            None => current.is_none().then(|| self.default_client()).flatten(),
        }
    }

    /// Every derivation's persisted definition, for `saveWorkspace`.
    pub fn derived_configs(&self) -> BTreeMap<String, DerivedTableConfig> {
        self.0.borrow().derived.configs()
    }

    pub fn is_derived(&self, name: &str) -> bool {
        self.0.borrow().derived.contains(name)
    }

    pub fn derived_names(&self) -> Vec<String> {
        self.0.borrow().derived.names()
    }

    /// The recorded definition of a derived `Table`.
    pub fn derived_config(&self, name: &str) -> Option<DerivedTableConfig> {
        self.0.borrow().derived.get(name).map(|x| x.config())
    }

    /// The name of a live derivation structurally equal to `config`.
    pub fn derived_find_structural(&self, config: &DerivedTableConfig) -> Option<String> {
        self.0.borrow().derived.find_structural(config)
    }

    /// `config` in the single-panel format, with a derived `table` inlined and
    /// its `client` named when the inlined chain's root `Table` is ambiguous.
    pub fn inline_viewer_config(
        &self,
        config: ViewerConfig<String, String>,
    ) -> ViewerConfig<String, TableRef> {
        let root = self.derived_ancestors(&config.table).pop();
        let client = match root {
            Some(root) if config.client.is_none() && self.is_ambiguous(&root) => self
                .0
                .borrow()
                .derived
                .get(&config.table)
                .map(|x| x.table().get_client().get_name().to_owned()),
            _ => config.client.clone(),
        };

        let mut config = config.map_table(|name| self.inline_table_ref(&name));
        config.panel.client = client;
        config
    }

    /// `name`'s definition as a self-contained [`TableRef`], recursively
    /// inlining each derived ancestor down to a concrete table name.
    pub fn inline_table_ref(&self, name: &str) -> TableRef {
        let ancestors = self.derived_ancestors(name);
        let Some(base) = ancestors.last() else {
            return TableRef::Name(name.to_owned());
        };

        let mut out = TableRef::Name(base.clone());
        let chain = std::iter::once(name)
            .chain(ancestors[..ancestors.len() - 1].iter().map(String::as_str))
            .collect::<Vec<_>>();

        for level in chain.into_iter().rev() {
            match self.derived_config(level) {
                Some(config) => {
                    out = TableRef::Derived(Box::new(DerivedTableConfig {
                        table: out,
                        client: None,
                        view_config: config.view_config,
                        unknown: UnknownKeys,
                    }));
                },
                None => return TableRef::Name(name.to_owned()),
            }
        }

        out
    }

    /// The `Table` names `name` derives from, nearest first.
    pub fn derived_ancestors(&self, name: &str) -> Vec<String> {
        self.0.borrow().derived.ancestors(name)
    }

    /// How many panels and derivations read `name`.
    pub fn derived_consumers(&self, name: &str) -> usize {
        let panels = self.panels();
        let data = self.0.borrow();
        let bound = panels
            .iter()
            .filter(|panel| {
                panel
                    .session
                    .get_table()
                    .map(|table| table.get_name().to_owned())
                    .or_else(|| panel.session.pending_table())
                    .is_some_and(|bound| bound == name)
            })
            .count();

        bound + data.derived.children(name).len()
    }

    /// Every session-only join `Table` this workspace created, by name.
    pub fn joins(&self) -> BTreeMap<String, JoinTable> {
        self.0.borrow().joins.clone()
    }

    /// How many panels, derivations and joins read `name`.
    pub fn table_consumers(&self, name: &str) -> usize {
        let joins = self
            .0
            .borrow()
            .joins
            .values()
            .filter(|join| join.left == name || join.right == name)
            .count();

        self.derived_consumers(name) + joins
    }

    pub fn register_join(&self, name: String, join: JoinTable) {
        self.0.borrow_mut().joins.insert(name, join);
        self.hosted_tables_changed().emit(());
    }

    /// Take a join out of the registry so the caller can await its deletion
    /// outside the borrow.
    pub fn take_join(&self, name: &str) -> Option<JoinTable> {
        let join = self.0.borrow_mut().joins.remove(name);
        if join.is_some() {
            self.hosted_tables_changed().emit(());
        }

        join
    }

    pub fn register_derived(&self, name: String, table: DerivedTable) {
        self.0.borrow_mut().derived.insert(name, table);
        self.hosted_tables_changed().emit(());
        self.mark_workspace();
    }

    /// Take a derivation out of the registry so the caller can await its
    /// deletion outside the borrow.
    pub fn take_derived(&self, name: &str) -> Option<DerivedTable> {
        let derived = self.0.borrow_mut().derived.remove(name);
        if derived.is_some() {
            self.hosted_tables_changed().emit(());
            self.mark_workspace();
        }

        derived
    }

    /// Which of `order` may be reused rather than rebuilt.
    pub fn derived_reusable(
        &self,
        order: &[String],
        configs: &BTreeMap<String, DerivedTableConfig>,
    ) -> std::collections::BTreeSet<String> {
        crate::derived::reusable(order, configs, &self.0.borrow().derived)
    }

    /// The definitions waiting on a parent that is not yet hosted.
    pub fn derived_pending(&self) -> BTreeMap<String, DerivedTableConfig> {
        self.0.borrow().derived.pending()
    }

    /// Whether `name` is a derived definition awaiting its parent, which a
    /// panel bind must PEND on rather than reject as unknown.
    pub fn is_derived_pending(&self, name: &str) -> bool {
        self.0.borrow().derived.pending().contains_key(name)
    }

    pub fn set_derived_pending(&self, pending: BTreeMap<String, DerivedTableConfig>) {
        let changed = {
            let mut data = self.0.borrow_mut();
            let changed = data.derived.pending() != pending;
            data.derived.set_pending(pending);
            changed
        };

        if changed {
            self.mark_workspace();
        }
    }
}
