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

//! Return dictionaries of the public `PerspectiveViewerElement` methods, the
//! counterparts of `options.rs`.

use std::collections::VecDeque;

use perspective_client::proto::ColumnType;
use serde::Serialize;
use serde_json::{Map, Value};

/// The `getRenderStats()` return.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct RenderTimerStats {
    /// The duration of each of the last 5 renders, in milliseconds.
    pub render_times: VecDeque<f64>,

    /// The renders since the last call.
    pub total_render_count: u32,

    /// The milliseconds since the last call.
    pub total_time: f64,

    /// The frame rate the last 5 renders alone would allow.
    pub virtual_fps: f64,

    /// The renders per second since the last call.
    pub actual_fps: f64,
}

/// One `getPluginConfigDefaults()` entry.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct PluginConfigDefaultsSlot {
    /// The plugin the defaults are limited to, every plugin when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,

    /// Values keyed like `plugin_config`.
    pub defaults: Map<String, Value>,
}

/// One `getColumnConfigDefaults()` entry.
#[derive(Clone, Serialize, schemars::JsonSchema)]
pub struct ColumnConfigDefaultsSlot {
    /// The plugin the defaults are limited to, every plugin when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,

    /// The view type the defaults are limited to, every type when absent.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub ty: Option<ColumnType>,

    /// Values keyed like one `columns_config` entry.
    pub defaults: Map<String, Value>,
}
