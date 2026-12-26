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

//! The API for the [`@perspective-dev/viewer`](https://perspective-dev.github.io)
//! JavaScript library.

// Required by yew's `html` macro.
#![recursion_limit = "1024"]
#![feature(const_type_name)]
#![feature(iter_intersperse)]
#![feature(stmt_expr_attributes)]
#![feature(try_blocks)]
#![allow(async_fn_in_trait)]
#![warn(
    clippy::all,
    clippy::panic_in_result_fn,
    clippy::fallible_impl_from,
    clippy::unneeded_field_pattern
)]
#![deny(clippy::await_holding_refcell_ref)]

#[cfg(feature = "llm-agent")]
mod agent;
pub mod components;
pub mod config;
pub mod custom_elements;
mod custom_events;
mod derived;
pub mod exprtk;
mod format;
mod js;
mod plugin_utils;
mod presentation;
mod root;

#[doc(hidden)]
pub mod queries;
mod renderer;
mod session;

#[doc(hidden)]
pub mod tasks;
pub mod ui;
pub mod utils;
mod workspace;

use std::cell::RefCell;

use perspective_js::utils::*;
use wasm_bindgen::prelude::*;

use crate::custom_elements::debug_plugin::PerspectiveDebugPluginElement;
use crate::custom_elements::viewer::PerspectiveViewerElement;
use crate::utils::{define_plain_web_component, define_web_component};

#[wasm_bindgen(typescript_custom_section)]
const TS_APPEND_CONTENT: &'static str = r#"
import type {
    ClientMetadata,
    ColumnType,
    ColumnWindow,
    DeleteOptions,
    Features,
    JoinOptions,
    OnRemoveData,
    OnUpdateData,
    OnUpdateOptions,
    Scalar,
    ServerInitOptions,
    ServerMetadata,
    SystemInfo,
    TableInitOptions,
    TableMetadata,
    TypedArrayWindow,
    UpdateOptions,
    ViewConfig,
    ViewConfigUpdate,
    ViewWindow,
} from "@perspective-dev/client";
import type { AgentConfigFields } from "../types/AgentConfigFields.d.ts";

export type * from "../types/ViewerConfig.d.ts";
export type * from "../types/ViewerConfigUpdate.d.ts";
export type * from "../types/ViewerConfigInitial.d.ts";
export type * from "../types/PluginStaticConfig.d.ts";
export type * from "../types/WorkspaceConfig.d.ts";
export type * from "../types/TableRef.d.ts";
export type * from "../types/DerivedTableConfig.d.ts";
export type * from "../types/WorkspaceConfigUpdate.d.ts";
export type * from "../types/ExportMethod.d.ts";
export type * from "../types/PanelOptions.d.ts";
export type * from "../types/RestoreOptions.d.ts";
export type * from "../types/RestoreWorkspaceOptions.d.ts";
export type * from "../types/AddPanelOptions.d.ts";
export type * from "../types/SaveWorkspaceOptions.d.ts";
export type * from "../types/ClientOptions.d.ts";
export type * from "../types/ExportOptions.d.ts";
export type * from "../types/GetTableOptions.d.ts";
export type * from "../types/GetClientOptions.d.ts";
export type * from "../types/GetViewOptions.d.ts";
export type * from "../types/GetViewMode.d.ts";
export type * from "../types/CustomNumberFormatConfig.d.ts";
export type * from "../types/NumberFormatStyle.d.ts";
export type * from "../types/Notation.d.ts";
export type * from "../types/DatetimeFormat.d.ts";
export type * from "../types/ConfigDefaultsOptions.d.ts";
export type * from "../types/ColumnConfigDefaultsOptions.d.ts";
export type * from "../types/CommandSchema.d.ts";
export type * from "../types/CommandSpec.d.ts";
export type * from "../types/CommandLocation.d.ts";
export type * from "../types/CommandSchemaOptions.d.ts";
export type * from "../types/PerspectiveHit.d.ts";
export type * from "../types/PerspectiveHitRef.d.ts";
export type * from "../types/AgentRequestTool.d.ts";
export type * from "../types/AgentRequest.d.ts";
export type * from "../types/AgentRequestMethod.d.ts";
export type * from "../types/AgentRequestCredentials.d.ts";
export type * from "../types/ResizeOptions.d.ts";
export type * from "../types/ResizeDimensions.d.ts";
export type * from "../types/RenderTimerStats.d.ts";
export type * from "../types/PluginConfigDefaultsSlot.d.ts";
export type * from "../types/ColumnConfigDefaultsSlot.d.ts";
export type * from "../types/AgentConfigFields.d.ts";
export type * from "../types/AgentSystemRole.d.ts";

export type ExportData =
    | string
    | ArrayBuffer
    | Blob
    | Record<string, unknown[]>
    | ViewerConfig;

import type {CustomNumberFormatConfig} from "../types/CustomNumberFormatConfig.d.ts";
import type {NumberFormatStyle} from "../types/NumberFormatStyle.d.ts";
import type {Notation} from "../types/Notation.d.ts";
import type {DatetimeFormat} from "../types/DatetimeFormat.d.ts";
import type {GetTableOptions} from "../types/GetTableOptions.d.ts";
import type {PanelOptions} from "../types/PanelOptions.d.ts";
import type {RestoreOptions} from "../types/RestoreOptions.d.ts";
import type {RestoreWorkspaceOptions} from "../types/RestoreWorkspaceOptions.d.ts";
import type {AddPanelOptions} from "../types/AddPanelOptions.d.ts";
import type {SaveWorkspaceOptions} from "../types/SaveWorkspaceOptions.d.ts";
import type {ConfigDefaultsOptions} from "../types/ConfigDefaultsOptions.d.ts";
import type {ColumnConfigDefaultsOptions} from "../types/ColumnConfigDefaultsOptions.d.ts";
import type {ExportOptions} from "../types/ExportOptions.d.ts";
import type {GetClientOptions} from "../types/GetClientOptions.d.ts";
import type {GetViewOptions} from "../types/GetViewOptions.d.ts";
import type {ClientOptions} from "../types/ClientOptions.d.ts";
import type {AgentRequestTool} from "../types/AgentRequestTool.d.ts";
import type {ViewerConfig} from "../types/ViewerConfig.d.ts";
import type {ViewerConfigUpdate} from "../types/ViewerConfigUpdate.d.ts";
import type {ViewerConfigInitial} from "../types/ViewerConfigInitial.d.ts";
import type {WorkspaceConfig} from "../types/WorkspaceConfig.d.ts";
import type {WorkspaceConfigUpdate} from "../types/WorkspaceConfigUpdate.d.ts";
import type {CommandSchema} from "../types/CommandSchema.d.ts";
import type {CommandSpec} from "../types/CommandSpec.d.ts";
import type {CommandLocation} from "../types/CommandLocation.d.ts";
import type {CommandSchemaOptions} from "../types/CommandSchemaOptions.d.ts";
import type {PerspectiveHit} from "../types/PerspectiveHit.d.ts";
import type {PerspectiveHitRef} from "../types/PerspectiveHitRef.d.ts";
import type {ResizeOptions} from "../types/ResizeOptions.d.ts";
import type {RenderTimerStats} from "../types/RenderTimerStats.d.ts";
import type {PluginConfigDefaultsSlot} from "../types/PluginConfigDefaultsSlot.d.ts";
import type {ColumnConfigDefaultsSlot} from "../types/ColumnConfigDefaultsSlot.d.ts";

/** A column of formatted values: one string and the UTF-16 end offset of each value in it. */
export interface FormattedColumn {
    text: string;
    ends: Uint32Array;
}

/**
 * A numeric column's `number_format`, as the Style tab writes it: the generated
 * `CustomNumberFormatConfig` with its flattened `style` and `notation`
 * families, which the generated type omits and exports separately.
 */
export type NumberFormatConfig = CustomNumberFormatConfig &
    Partial<NumberFormatStyle> &
    Partial<Notation>;

/** A datetime column's `date_format`, a subset of `Intl.DateTimeFormatOptions`. */
export type DateFormatConfig = DatetimeFormat;

/** The `date_format` options that apply individually rather than as one group. */
export type DateFormatModifiers = Pick<DateFormatConfig, "timeZone" | "hour12">;

/**
 * A formatter for the values of a column of `column_type`, or `undefined` for
 * a type whose values are not formatted, given the column's `number_format`
 * or `date_format` and the calling plugin's default for the same key.
 *
 * @example
 * ```javascript
 * const formatter = viewer.plugin_utils.formatter("float", { style: "percent" });
 * console.log(formatter.format(0.25));
 * ```
 */
export function formatter(
    column_type: ColumnType,
    format?: NumberFormatConfig | DateFormatConfig,
    defaults?: NumberFormatConfig | DateFormatConfig,
): Formatter | undefined;

/**
 * Whether the `date_format` `format` sets any of the keys that apply as one
 * group (a preset or any date or time part), rather than only `timeZone` or
 * `hour12`.
 */
export function has_date_format_shape(format?: DateFormatConfig): boolean;

/**
 * The keys of the `date_format` `format` that apply individually, `timeZone`
 * and `hour12`, or `undefined` when it sets neither.
 */
export function date_format_modifiers(
    format?: DateFormatConfig,
): DateFormatModifiers | undefined;

/** A color's red, green and blue channels, each in `[0, 255]`. */
export type RGB = [number, number, number];

/** One stop of a color scale: a color at `offset` in `[0, 1]`. */
export interface GradientStopRgb {
    rgb: RGB;
    offset: number;
}

/** A surface a command schema is evaluated for. */
export type PerspectiveCommandLocation = CommandLocation;

/**
 * A window of a plugin's viewport, in the shape of the parsed
 * `to_columns_string({ id: true })` result and the `column_paths()` area.
 */
export interface PerspectiveViewFrame {
    /** The view row index of `data`'s first entry. */
    start_row: number;

    /** The view column index of `paths[0]`. */
    start_col: number;

    /** The `data` key of each column from `start_col`. */
    paths: string[];

    /** One level per `split_by` plus the column name, each over `paths`. */
    column_paths: Scalar[][];

    /** Columns keyed by path, with `__ROW_PATH__` and `__ID__` when present. */
    data: Record<string, unknown[]>;
}

/** What a plugin rendered at a viewport point, before the viewer resolves it. */
export interface PerspectiveHitTest {
    frame: PerspectiveViewFrame;
    ref: PerspectiveHitRef;
}

/** One `queryCommands()` result: the context the schema saw and what it returned. */
export interface PerspectiveCommands {
    context: PerspectiveCommandContext;
    commands: CommandSpec[];
}

/** What a command schema is evaluated against. */
export interface PerspectiveCommandContext {
    location: PerspectiveCommandLocation;

    /** The targeted panel, absent only at zero panels. */
    panel?: string;

    /** The name of the panel's `Table`. */
    table?: string;

    /** The name of the panel's plugin. */
    plugin?: string;

    /** The panel's view config, as `getViewConfig()` reports it. */
    view_config?: ViewConfig;

    /** Viewport coordinates of the pointer that initiated the command, for the context menu. */
    point?: { x: number; y: number };

    /** What the plugin rendered at the location, absent over tabs and chrome. */
    hit?: PerspectiveHit;
}

/** A synchronous, effect-free function declaring the commands for a context. */
export type PerspectiveCommandSchema = (
    context: PerspectiveCommandContext,
) => CommandSchema;

/** The `detail` of a `perspective-command` event. */
export interface PerspectiveCommandEventDetail {
    key: string;
    context: PerspectiveCommandContext;
}

/** A tool the viewer's LLM agent runs by calling `execute`. */
export interface AgentFunctionTool {
    /** What the tool does and returns, the only thing the model knows about it. */
    description: string;

    /** A JSON Schema with `"type": "object"` for the arguments, sent to the provider verbatim. */
    parameters?: Record<string, unknown>;

    /** The entitlement that grants this tool, which is always offered without one. */
    entitlement?: string;

    /** Whether `entitlement` is only granted when `agentConfig()` names it. */
    opt_in?: boolean;

    /**
     * Runs the tool, returning or resolving a JSON-serializable result; a throw is reported to the model.
     * A string is the source of an ES module whose default export is this function.
     */
    execute: string | ((args: any, context: AgentToolContext) => unknown);
}

/** A tool offered to the viewer's LLM agent, an entry of `AgentDocs.tools`. */
export type AgentTool = AgentFunctionTool | AgentRequestTool;

/** What `AgentFunctionTool.execute` receives besides its arguments. */
export interface AgentToolContext {
    /** Aborts when the agent turn awaiting the call is stopped, reset or reconfigured. */
    signal: AbortSignal;

    /** Aborts when the viewer is deleted. */
    closed: AbortSignal;

    /** The element whose agent made the call. */
    viewer: PerspectiveViewerElement;

    /** The `agentConfig({docs})` object the tool came from. */
    docs: AgentDocs;

    /** An object every tool call on this viewer shares, kept until it is deleted. */
    state: Record<string, any>;
}

/** The agent's tools, keyed by tool name. */
export type AgentTools = Record<string, AgentTool>;

/** One entry of the corpus `search_docs` searches. */
export interface AgentDocsEntry {
    title?: string;
    path?: string;
    text: string;
}

/** The contents of the packaged docs asset. */
export interface AgentDocs {
    /** The agent's instructions. */
    preamble?: string;

    /** The message added to a turn's final model request. */
    nudge?: string;

    /** Every tool the agent has. */
    tools?: AgentTools;

    /** The corpus `search_docs` searches. */
    chunks?: AgentDocsEntry[];
}

/** An `agentConfig({docs})` source: the packaged docs asset in any fetchable form. */
export type AgentDocsSource = string | ArrayBuffer | Response | AgentDocs;

/** The `agentConfig()` argument, requiring exactly one of `url` or `engine`. */
export interface AgentConfig extends AgentConfigFields {
    /** An in-page engine with an OpenAI-compatible `chat.completions.create(request)` method. */
    engine?: object;

    /** The agent's instructions, tools and corpus; `agentConfig()` warns without them. */
    docs?: AgentDocsSource | Promise<AgentDocsSource>;
}
"#;

/// Register a plugin globally, skipping a tag name which is already
/// registered.
///
/// # Arguments
///
/// - `name` - The plugin's Custom Element tag name.
/// - `registry` - The registry `name` is defined in, the global
///   `customElements` when omitted.
#[wasm_bindgen]
#[allow(non_snake_case)]
pub fn registerPlugin(
    name: &str,
    #[wasm_bindgen(unchecked_param_type = "CustomElementRegistry | undefined")] registry: JsValue,
) {
    use crate::renderer::*;
    PLUGIN_REGISTRY.register_plugin(name, registry);
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "Record<string, unknown> | null")]
    pub type JsConfigDefaults;

    #[wasm_bindgen(typescript_type = "ConfigDefaultsOptions")]
    pub type JsConfigDefaultsOptions;

    #[wasm_bindgen(typescript_type = "ColumnConfigDefaultsOptions")]
    pub type JsColumnConfigDefaultsOptions;

    #[wasm_bindgen(typescript_type = "PluginConfigDefaultsSlot[]")]
    pub type JsPluginConfigDefaultsSlots;

    #[wasm_bindgen(typescript_type = "ColumnConfigDefaultsSlot[]")]
    pub type JsColumnConfigDefaultsSlots;
}

fn defaults_options<T: Default + serde::de::DeserializeOwned>(
    options: Option<impl Into<JsValue>>,
) -> ApiResult<T> {
    match options {
        None => Ok(T::default()),
        Some(options) => Ok(options.into().into_serde_ext()?),
    }
}

/// Merge `defaults` into the `plugin_config` defaults every
/// `<perspective-viewer>` on the page applies, where a `null` value removes a
/// default and a `null` `defaults` clears the slot.
///
/// # Arguments
///
/// - `defaults` - Values keyed like `plugin_config`, or `null`.
/// - `options.plugin` - Limits the defaults to the named plugin.
///
/// # JavaScript Examples
///
/// ```javascript
/// customElements.get("perspective-viewer").setPluginConfigDefaults({group_pad: 10});
/// ```
#[wasm_bindgen]
#[allow(non_snake_case)]
pub fn setPluginConfigDefaults(
    defaults: JsConfigDefaults,
    options: Option<JsConfigDefaultsOptions>,
) -> ApiResult<()> {
    let config::ConfigDefaultsOptions { plugin } = defaults_options(options)?;
    renderer::set_plugin_config_defaults(&defaults, plugin.as_deref())
}

/// Merge `defaults` into the `columns_config` defaults every
/// `<perspective-viewer>` on the page applies, where a `null` value removes a
/// default and a `null` `defaults` clears the slot.
///
/// # Arguments
///
/// - `defaults` - Values keyed like one `columns_config` entry, or `null`.
/// - `options.plugin` - Limits the defaults to the named plugin.
/// - `options.type` - Limits the defaults to columns of this view type.
///
/// # JavaScript Examples
///
/// ```javascript
/// customElements
///     .get("perspective-viewer")
///     .setColumnConfigDefaults({date_format: {timeZone: "UTC"}}, {type: "datetime"});
/// ```
#[wasm_bindgen]
#[allow(non_snake_case)]
pub fn setColumnConfigDefaults(
    defaults: JsConfigDefaults,
    options: Option<JsColumnConfigDefaultsOptions>,
) -> ApiResult<()> {
    let config::ColumnConfigDefaultsOptions { plugin, ty } = defaults_options(options)?;
    renderer::set_column_config_defaults(&defaults, plugin.as_deref(), ty.as_deref())
}

/// The `plugin_config` defaults set by [`setPluginConfigDefaults`], one entry
/// per slot.
#[wasm_bindgen]
#[allow(non_snake_case)]
pub fn getPluginConfigDefaults() -> ApiResult<JsPluginConfigDefaultsSlots> {
    Ok(renderer::get_plugin_config_defaults()?.unchecked_into())
}

/// The `columns_config` defaults set by [`setColumnConfigDefaults`], one entry
/// per slot.
#[wasm_bindgen]
#[allow(non_snake_case)]
pub fn getColumnConfigDefaults() -> ApiResult<JsColumnConfigDefaultsSlots> {
    Ok(renderer::get_column_config_defaults()?.unchecked_into())
}

/// Register this crate's Custom Elements in the browser's current session.
///
/// This must occur before calling any public API methods on these Custom
/// Elements from JavaScript, as the methods themselves won't be defined yet.
/// By default, this crate does not register `PerspectiveViewerElement` (as to
/// preserve backwards-compatible synchronous API).
#[cfg(not(feature = "external-bootstrap"))]
#[wasm_bindgen(js_name = "init")]
pub fn js_init(
    module: js_sys::WebAssembly::Module,
    url: web_sys::Url,
    #[wasm_bindgen(unchecked_param_type = "unknown")] plugin_utils: JsValue,
    #[wasm_bindgen(unchecked_param_type = "CustomElementRegistry")] internal_registry: JsValue,
) {
    perspective_js::utils::set_panic_hook();
    perspective_js::utils::set_global_logging();
    crate::plugin_utils::set_plugin_utils(plugin_utils);
    crate::utils::set_internal_registry(internal_registry);
    define_web_components!("export * as psp from '../../perspective-viewer.js'");
    MODULE.with_borrow_mut(|f| {
        *f = Some((module, url));
    });

    tracing::info!("Perspective initialized.");
}

thread_local! {
    static MODULE: RefCell<Option<(js_sys::WebAssembly::Module, web_sys::Url)>> = RefCell::default();
}

#[cfg(not(feature = "external-bootstrap"))]
#[wasm_bindgen(js_name = "get_wasm_module")]
pub fn js_get_module() -> Result<js_sys::WebAssembly::Module, JsValue> {
    MODULE
        .with_borrow(|f| f.clone().map(|x| x.0))
        .ok_or_else(|| "Uninited module".into())
}

#[cfg(not(feature = "external-bootstrap"))]
#[wasm_bindgen(js_name = "get_worker_url")]
pub fn js_get_worker_url() -> Result<web_sys::Url, JsValue> {
    MODULE
        .with_borrow(|f| f.clone().map(|x| x.1))
        .ok_or_else(|| "Uninited module".into())
}

/// Register this crate's Custom Elements with `registry`, skipping tag names
/// it already defines.
#[wasm_bindgen(js_name = "define_custom_elements")]
pub fn js_define_custom_elements(
    #[wasm_bindgen(unchecked_param_type = "CustomElementRegistry")] registry: JsValue,
) {
    crate::utils::define_web_components(&registry);
}

/// Build this crate's Web Component classes, given a Perspective module.
///
/// This function shouldn't be called directly;  instead, use the
/// `define_web_components!` macro to both call this method and hook the
/// wasm_bindgen module object.
pub fn bootstrap_web_components(psp: &JsValue) {
    define_web_component::<PerspectiveViewerElement>(psp);
    define_web_component::<PerspectiveDebugPluginElement>(psp);
    define_plain_web_component(crate::components::main_panel::PANEL_TAB_TAG);
}

/// Defining the web components needs an extern struct to reference the
/// generated JavaSript glue. This is parameterized by an attribute macro which
/// needs to be determined by the top-level compiled module - the JavaScript
/// glue code emitted by `wasm-bindgen-cli`.
#[macro_export]
macro_rules! define_web_components {
    ($x:expr) => {{
        #[wasm_bindgen::prelude::wasm_bindgen(inline_js = $x)]
        extern "C" {
            #[wasm_bindgen::prelude::wasm_bindgen(js_name = "psp")]
            #[wasm_bindgen::prelude::wasm_bindgen(thread_local_v2)]
            pub static PSP: wasm_bindgen::prelude::JsValue;
        }

        PSP.with(|x| $crate::bootstrap_web_components(x));
    }};
}
