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

use std::collections::HashMap;

use perspective_client::config::{Scalar, ViewConfig, ViewConfigUpdate};
use serde::{Deserialize, Serialize};

use super::JsOf;

/// The commands a command schema offers for one context.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize, schemars::JsonSchema)]
pub struct CommandSchema {
    pub commands: Vec<CommandSpec>,
}

/// One row a command schema contributes to a menu.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(tag = "kind")]
pub enum CommandSpec {
    /// A command the user can pick, reported back by its `key`.
    Command {
        key: String,
        label: String,

        #[serde(default, skip_serializing_if = "Option::is_none")]
        disabled: Option<bool>,

        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,

        /// Tooltip text where the command is a button, the `label` when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },

    /// A labelled submenu of further commands.
    Group {
        key: String,
        label: String,
        commands: Vec<CommandSpec>,
    },
}

/// A surface a command schema can be evaluated for.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum CommandLocation {
    ContextMenu,
    DatagridRow,
    DatagridCell,
    ChartTooltip,
}

/// Options for the `setCommandSchema()` method.
#[derive(Clone, Debug, Default, Deserialize, schemars::JsonSchema)]
pub struct CommandSchemaOptions {
    /// The surfaces the schema is evaluated for, `["context-menu"]` when
    /// omitted.
    pub scopes: Option<Vec<CommandLocation>>,
}

/// A location in a `PerspectiveViewFrame`'s coordinates: a view row and/or a
/// view column index.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize, schemars::JsonSchema)]
pub struct PerspectiveHitRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<u32>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<u32>,
}

/// Which axes a `PerspectiveHit` addresses.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PerspectiveHitKind {
    Cell,
    Row,
    Column,
}

/// What a plugin rendered at a location, resolved against its view frame.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, schemars::JsonSchema)]
pub struct PerspectiveHit {
    pub kind: PerspectiveHitKind,

    /// The view row index at draw time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<u32>,

    /// The view column index at draw time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<u32>,

    /// The row's `__ID__`: its index value(s), or its `group_by` path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Vec<Scalar>>,

    /// The `group_by` values of the row, outermost first.
    pub row_path: Vec<Scalar>,

    /// The `split_by` values of the column, outermost first.
    pub column_path: Vec<Scalar>,

    /// The column targeted, as in `perspective-click`.
    pub column_names: Vec<String>,

    /// The cell's value, for a `"cell"` hit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Scalar>,

    /// A `restore()` patch whose filters select the target.
    pub config: ViewConfigUpdate,
}

/// A window of a plugin's viewport, in the shape of the parsed
/// `to_columns_string({ id: true })` result and the `column_paths()` area.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct PerspectiveViewFrame {
    /// The view row index of `data`'s first entry.
    pub start_row: u32,

    /// The view column index of `paths[0]`.
    pub start_col: u32,

    /// The `data` key of each column from `start_col`.
    pub paths: Vec<String>,

    /// One level per `split_by` plus the column name, each over `paths`.
    pub column_paths: Vec<Vec<Scalar>>,

    /// Columns keyed by path, with `__ROW_PATH__` and `__ID__` when present.
    #[schemars(extend("x-ts-type" = "Record<string, unknown[]>"))]
    pub data: JsOf<HashMap<String, Vec<Scalar>>>,
}

/// What a plugin rendered at a viewport point, before the viewer resolves it.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct PerspectiveHitTest {
    pub frame: PerspectiveViewFrame,
    pub r#ref: PerspectiveHitRef,
}

/// Viewport coordinates.
#[derive(Clone, Copy, Debug, Serialize, schemars::JsonSchema)]
#[schemars(inline)]
pub struct ViewportPoint {
    pub x: f64,
    pub y: f64,
}

/// What a command schema is evaluated against.
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct PerspectiveCommandContext {
    pub location: CommandLocation,

    /// The targeted panel, absent only at zero panels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel: Option<String>,

    /// The name of the panel's `Table`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,

    /// The name of the panel's plugin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,

    /// The panel's view config, as `getViewConfig()` reports it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view_config: Option<JsOf<ViewConfig>>,

    /// Viewport coordinates of the pointer that initiated the command, for the
    /// context menu.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub point: Option<ViewportPoint>,

    /// What the plugin rendered at the location, absent over tabs and chrome.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hit: Option<PerspectiveHit>,
}

/// One `queryCommands()` result: the context the schema saw and what it
/// returned.
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct PerspectiveCommands {
    pub context: JsOf<PerspectiveCommandContext>,
    pub commands: JsOf<Vec<CommandSpec>>,
}

/// The `detail` of a `perspective-command` event.
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct PerspectiveCommandEventDetail {
    pub key: String,
    pub context: JsOf<PerspectiveCommandContext>,
}
