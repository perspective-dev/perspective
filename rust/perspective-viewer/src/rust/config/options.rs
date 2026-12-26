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

//! Argument dictionaries for the public `PerspectiveViewerElement` methods.
//! Each derives `schemars::JsonSchema`, from which `rust/typegen` generates
//! its TypeScript type (re-exported from the crate's
//! `typescript_custom_section`) alongside the config types, rather than
//! hand-maintained.

use perspective_client::proto::ColumnType;
use serde::Deserialize;

use crate::config::ExportMethod;

/// Options for the `resize()` method.
#[derive(Deserialize, Default, schemars::JsonSchema)]
pub struct ResizeOptions {
    /// The plugin container's size to assume while resizing, measured when
    /// omitted.
    pub dimensions: Option<ResizeDimensions>,
}

/// A size in pixels.
#[derive(Deserialize, Clone, Copy, schemars::JsonSchema)]
pub struct ResizeDimensions {
    pub width: f64,
    pub height: f64,
}

/// Selects the target panel of a panel-scoped `<perspective-viewer>` method;
/// the active panel when `panel` is omitted.
#[derive(Deserialize, Default, schemars::JsonSchema)]
pub struct PanelOptions {
    pub panel: Option<String>,
}

/// Options for the `restore()` method.
#[derive(Deserialize, Default, schemars::JsonSchema)]
pub struct RestoreOptions {
    /// The target panel; the active panel when omitted.
    pub panel: Option<String>,

    /// When `true`, a config that was applied and then failed to render only
    /// rejects the returned `Promise`, without raising the panel's visible
    /// error state.
    pub suppress_errors: Option<bool>,

    /// When `true`, a `table` no loaded client hosts yet leaves the panel
    /// empty and pending until the table is created, instead of the default
    /// error.
    pub wait_for_table: Option<bool>,

    /// When `true`, the panel's plugin is updated even if the config changes
    /// nothing, instead of the default no-op.
    pub force: Option<bool>,
}

/// Options for the `restoreWorkspace()` method.
#[derive(Deserialize, Default, schemars::JsonSchema)]
pub struct RestoreWorkspaceOptions {
    /// As `RestoreOptions::wait_for_table`, applied to every panel entry.
    pub wait_for_table: Option<bool>,

    /// As `RestoreOptions::force`, applied to every visible panel.
    pub force: Option<bool>,
}

/// Options for the `addPanel()` method.
#[derive(Deserialize, Default, schemars::JsonSchema)]
pub struct AddPanelOptions {
    /// As `RestoreOptions::wait_for_table`.
    pub wait_for_table: Option<bool>,
}

/// The `eject` argument: the loaded client to remove by name; the active
/// panel's client when omitted.
#[derive(Deserialize, Default, schemars::JsonSchema)]
pub struct ClientOptions {
    pub client: Option<String>,
}

/// The `download` / `export` / `copy` argument: the `ExportMethod` and target
/// panel.
#[derive(Deserialize, Default, schemars::JsonSchema)]
pub struct ExportOptions {
    #[schemars(with = "Option<ExportMethod>")]
    pub method: Option<String>,

    pub panel: Option<String>,
}

/// The `getTable` argument: whether to `wait` for a `Table`, and the target
/// panel.
#[derive(Deserialize, Default, schemars::JsonSchema)]
pub struct GetTableOptions {
    pub wait: Option<bool>,

    pub panel: Option<String>,
}

/// How `getView` resolves the `View` it returns.
#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum GetViewMode {
    /// The panel's own bound `View`, which the viewer replaces on config
    /// change and deletes on auto-pause or `delete()`; rejects when none is
    /// bound.
    #[default]
    Live,

    /// A caller-owned `View` built from the panel's effective config,
    /// independent of the render lifecycle.
    Clone,

    /// `live` when the panel has a bound `View`, else `clone`.
    Auto,
}

/// The `getView` argument: the `mode` and the target panel.
#[derive(Deserialize, Default, schemars::JsonSchema)]
pub struct GetViewOptions {
    pub mode: Option<GetViewMode>,

    pub panel: Option<String>,
}

/// The `getClient` argument: whether to `wait` for a `Client`, and the target
/// panel.
#[derive(Deserialize, Default, schemars::JsonSchema)]
pub struct GetClientOptions {
    pub wait: Option<bool>,

    pub panel: Option<String>,
}

/// Options for the `saveWorkspace()` method.
#[derive(Deserialize, Default, schemars::JsonSchema)]
pub struct SaveWorkspaceOptions {
    /// When `true`, the emitted `palette` is the full set the element
    /// holds rather than only the values the panels reference.
    #[serde(default)]
    pub full_palette: Option<bool>,
}

/// Options for the static `setPluginConfigDefaults()` method.
#[derive(Deserialize, Default, schemars::JsonSchema)]
pub struct ConfigDefaultsOptions {
    /// Limits the defaults to the named plugin.
    pub plugin: Option<String>,
}

/// Options for the static `setColumnConfigDefaults()` method.
#[derive(Deserialize, Default, schemars::JsonSchema)]
pub struct ColumnConfigDefaultsOptions {
    /// Limits the defaults to the named plugin.
    pub plugin: Option<String>,

    /// Limits the defaults to columns of this view type.
    #[serde(rename = "type")]
    #[schemars(with = "Option<ColumnType>")]
    pub ty: Option<String>,
}
