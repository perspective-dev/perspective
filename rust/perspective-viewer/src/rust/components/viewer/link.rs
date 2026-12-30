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

//! What reaches the root's state from outside it: each method runs one of
//! its handlers, after whichever is running now, and draws once what they
//! changed.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use futures::channel::oneshot::Sender;
use perspective_js::utils::ApiResult;
use perspective_ui::{Store, after_commit, batch, untracked};
use wasm_bindgen::JsValue;

use super::msg::{Divider, DrawerWaiters, MasterSelection, PaneTarget};
use super::render::Shown;
use super::{Context, PerspectiveViewer, PerspectiveViewerProps};
use crate::components::settings_panel::SelectedTab;
use crate::components::workspace_panel::WorkspaceTab;
use crate::config::SettingsUpdate;
use crate::presentation::{ColumnSettingsTab, ColumnSettingsTarget, OpenColumnSettings};
use crate::utils::{Callback, Completion};

type Action = Box<dyn FnOnce(&mut PerspectiveViewer, &Context) -> bool>;

/// The root's state, what it last showed, and the handlers waiting to run.
pub(super) struct Host {
    pub props: PerspectiveViewerProps,
    pub state: RefCell<Option<PerspectiveViewer>>,
    pub handled: Store<Shown>,
    queue: RefCell<VecDeque<Action>>,
    is_running: Cell<bool>,
}

impl Host {
    pub fn new(props: PerspectiveViewerProps) -> Rc<Self> {
        Rc::new(Self {
            props,
            state: RefCell::default(),
            handled: Store::new(Shown::default()),
            queue: RefCell::default(),
            is_running: Cell::new(false),
        })
    }
}

/// Runs the root's handlers, and does nothing once the root is unmounted.
#[derive(Clone, Default)]
pub struct Link(Weak<Host>);

impl Link {
    pub(super) fn new(host: &Rc<Host>) -> Self {
        Self(Rc::downgrade(host))
    }

    /// Run `action` on the root's state after whichever is running, and
    /// draw again where it says the state changed.
    pub(super) fn send(
        &self,
        action: impl FnOnce(&mut PerspectiveViewer, &Context) -> bool + 'static,
    ) {
        let Some(host) = self.0.upgrade() else {
            return;
        };

        host.queue.borrow_mut().push_back(Box::new(action));
        if host.is_running.replace(true) {
            return;
        }

        if host.state.borrow().is_none() {
            host.is_running.set(false);
            return;
        }

        let ctx = Context {
            props: host.props.clone(),
            link: self.clone(),
        };

        while !host.queue.borrow().is_empty() {
            batch(|| {
                loop {
                    let next = host.queue.borrow_mut().pop_front();
                    let Some(action) = next else {
                        break;
                    };

                    let mut state = host.state.borrow_mut();
                    let Some(this) = state.as_mut() else {
                        break;
                    };

                    if action(this, &ctx) {
                        let link = self.clone();
                        after_commit(move || link.rendered());
                        let shown = untracked(|| this.shown(&ctx));
                        drop(state);
                        host.handled.swap(shown);
                    }
                }
            });
        }

        host.is_running.set(false);
    }

    /// A callback which calls `f` with this link.
    pub fn callback<T: 'static>(&self, f: impl Fn(&Link, T) + 'static) -> Callback<T> {
        let link = self.clone();
        Callback::from(move |x| f(&link, x))
    }

    /// A callback which calls `f` with this link, drawing once whatever it
    /// runs.
    pub(super) fn batch_callback<T: 'static>(&self, f: impl Fn(&Link, T) + 'static) -> Callback<T> {
        let link = self.clone();
        Callback::from(move |x| batch(|| f(&link, x)))
    }

    /// Run the handlers sent before the root's state was made.
    pub(super) fn start(&self) {
        self.send(|_, _| false)
    }

    pub(super) fn rendered(&self) {
        self.send(|this, ctx| {
            this.rendered(ctx);
            false
        })
    }

    pub(super) fn redraw(&self) {
        self.send(|_, _| true)
    }

    /// Follow the workspace's active panel and draw the panel set again.
    pub fn layout_changed(&self) {
        self.send(|this, ctx| this.on_layout_changed(ctx))
    }

    pub fn resize(&self) {
        self.send(|this, _| {
            this.on_resize.emit(());
            false
        })
    }

    pub fn reset(&self, all: bool, completion: Option<Completion>) {
        self.send(move |this, ctx| this.on_reset(ctx, all, completion))
    }

    pub fn reset_panel(&self, id: Option<String>, all: bool, completion: Option<Completion>) {
        self.send(move |this, ctx| this.on_reset_panel(ctx, id, all, completion))
    }

    pub fn set_active_panel(&self, id: String, completion: Option<Completion>) {
        self.send(move |this, ctx| this.on_set_active_panel(ctx, id, completion))
    }

    pub fn close_panel(&self, id: String, completion: Option<Completion>) {
        self.send(move |this, ctx| this.on_close_panel(ctx, id, completion))
    }

    pub(super) fn panel_closed(&self, id: String) {
        self.send(move |this, ctx| this.on_panel_closed(ctx, id))
    }

    pub fn commit_workspace_restore(&self, id: String) {
        self.send(move |this, ctx| this.on_commit_workspace_restore(ctx, id))
    }

    pub(super) fn duplicate_panel(&self, id: String) {
        self.send(move |this, ctx| this.on_duplicate_panel(ctx, id))
    }

    pub(super) fn derive_panel(&self, id: String) {
        self.send(move |this, ctx| this.on_derive_panel(ctx, id))
    }

    pub(super) fn new_panel(&self, id: String) {
        self.send(move |this, ctx| this.on_new_panel(ctx, id))
    }

    pub(super) fn new_panel_from(&self, client: String, table: String) {
        self.send(move |this, ctx| this.on_new_panel_from(ctx, client, table))
    }

    pub(super) fn toggle_master(&self, id: String) {
        self.send(move |this, ctx| this.on_toggle_master(ctx, id))
    }

    pub(super) fn master_contribution(&self, panel: String, selection: Option<MasterSelection>) {
        self.send(move |this, ctx| this.on_master_contribution(ctx, panel, selection))
    }

    pub(super) fn remove_global_filter(&self, index: usize) {
        self.send(move |this, ctx| this.on_remove_global_filter(ctx, index))
    }

    /// Open or close the settings, after the panels are drawn at the size
    /// they will have.
    pub fn toggle_settings(
        &self,
        update: Option<SettingsUpdate>,
        announce: bool,
        resolve: Option<Sender<ApiResult<JsValue>>>,
    ) {
        self.send(move |this, ctx| this.on_toggle_settings_init(ctx, update, announce, resolve))
    }

    pub(super) fn toggle_settings_complete(
        &self,
        update: SettingsUpdate,
        column: Option<ColumnSettingsTarget>,
        resolve: Sender<()>,
    ) {
        self.send(move |this, ctx| this.on_toggle_settings_complete(ctx, update, column, resolve))
    }

    pub(super) fn divider_move(&self, divider: Divider, target: PaneTarget) {
        self.send(move |this, ctx| this.on_divider_move(ctx, divider, target))
    }

    pub(super) fn divider_pump(&self, divider: Divider) {
        self.send(move |this, ctx| this.on_divider_pump(ctx, divider))
    }

    pub(super) fn divider_commit(&self, divider: Divider, target: PaneTarget) {
        self.send(move |this, ctx| this.on_divider_commit(ctx, divider, target))
    }

    pub(super) fn divider_finish(&self, divider: Divider) {
        self.send(move |this, ctx| this.on_divider_finish(ctx, divider))
    }

    pub(super) fn settings_panel_tab_changed(&self, tab: SelectedTab) {
        self.send(move |this, _| this.on_settings_panel_tab_changed(tab))
    }

    pub(super) fn settings_panel_auto_width(&self, width: f64) {
        self.send(move |this, ctx| this.on_settings_panel_auto_width(ctx, width))
    }

    pub fn open_column_settings(
        &self,
        target: Option<ColumnSettingsTarget>,
        tab: Option<ColumnSettingsTab>,
        sender: Option<Sender<()>>,
        toggle: bool,
    ) {
        self.send(move |this, ctx| this.on_open_column_settings(ctx, target, tab, sender, toggle))
    }

    pub(super) fn open_settings_with_column(&self, target: ColumnSettingsTarget) {
        self.send(move |this, ctx| this.on_open_settings_with_column(ctx, target))
    }

    pub(super) fn column_settings_panel_auto_width(&self, width: f64) {
        self.send(move |this, ctx| this.on_column_settings_panel_auto_width(ctx, width))
    }

    pub(super) fn toggle_column_settings_pin(&self) {
        self.send(|this, ctx| this.on_toggle_column_settings_pin(ctx))
    }

    pub(super) fn toggle_column_settings_pin_complete(&self, resolve: Sender<()>) {
        self.send(move |this, _| this.on_toggle_column_settings_pin_complete(resolve))
    }

    pub(super) fn column_settings_tab_changed(&self, tab: ColumnSettingsTab) {
        self.send(move |this, ctx| this.on_column_settings_tab_changed(ctx, tab))
    }

    pub(super) fn toggle_debug(&self) {
        self.send(|this, ctx| this.on_toggle_debug(ctx))
    }

    pub fn toggle_workspace_drawer(&self, force: Option<bool>, resolve: Option<Sender<()>>) {
        self.send(move |this, ctx| this.on_toggle_workspace_drawer(ctx, force, resolve))
    }

    pub(super) fn toggle_workspace_drawer_pin(&self) {
        self.send(|this, ctx| this.on_toggle_workspace_drawer_pin(ctx))
    }

    pub(super) fn workspace_drawer_commit(&self, resolve: Sender<()>, waiters: DrawerWaiters) {
        self.send(move |this, ctx| this.on_workspace_drawer_commit(ctx, resolve, waiters))
    }

    pub(super) fn workspace_tab_changed(&self, tab: WorkspaceTab) {
        self.send(move |this, _| this.on_workspace_tab_changed(tab))
    }

    pub(super) fn status_indicator_clicked(&self) {
        self.send(|this, ctx| this.on_status_indicator_clicked(ctx))
    }

    pub(super) fn update_column_settings(&self, open: OpenColumnSettings) {
        self.send(move |this, ctx| this.on_update_column_settings(ctx, open))
    }

    pub(super) fn update_column_settings_commit(&self, resolve: Sender<()>) {
        self.send(move |this, _| this.on_update_column_settings_commit(resolve))
    }
}
