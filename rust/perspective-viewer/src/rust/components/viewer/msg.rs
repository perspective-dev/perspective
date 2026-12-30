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

//! The types the root's handlers are called with.

use std::cell::RefCell;
use std::rc::Rc;

use futures::channel::oneshot::Sender;
use perspective_client::config::Filter;

/// The filter-bearing payload of a master panel's selection or click event
/// (`on_master_contribution`), as decoded by the host listeners in
/// [`super::wiring`].
#[derive(Debug)]
pub struct MasterSelection {
    /// The event's filter clauses (`insertFilters` for the select-detail
    /// family, `config.filter` for clicks) — BEFORE the master's own stored
    /// filters are subtracted (see `on_master_contribution`).
    pub filters: Vec<Filter>,

    /// A synthesized clicked-cell `[column, "==", value]` clause, used when
    /// `filters` derives to nothing — e.g. a FLAT (un-grouped) datagrid
    /// master, whose clicks carry no group-by path to filter on.
    pub cell_fallback: Option<Filter>,

    /// Whether an event deriving no clause and carrying no `cell_fallback`
    /// clears the panel's contribution rather than leaving it untouched.
    pub clear_if_underivable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Divider {
    Settings,
    ColumnSettings,
    Workspace,
}

impl Divider {
    /// The shadow-DOM selector of the divider's resizable pane (pane 0 of
    /// its `SplitPanel`; the flex-fill pane renders bare).
    pub fn pane_selector(self) -> &'static str {
        match self {
            Self::Settings => "#app_panel > .split-panel-child",
            Self::ColumnSettings => "#modal_panel > .split-panel-child",
            Self::Workspace => "#workspace_drawer > .split-panel-child",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneTarget {
    Width(i32),
    Natural,
}

/// The `toggleWorkspaceConfig()` completions a workspace-drawer commit
/// resolves once its geometry has settled.
pub type DrawerWaiters = Rc<RefCell<Vec<Sender<()>>>>;
