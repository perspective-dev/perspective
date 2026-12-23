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

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

use super::client::protocol::{FunctionDef, ToolDef};
use super::docs::DocsBundle;
use super::tool::Tool;
use crate::custom_elements::viewer::PerspectiveViewerElement;

/// The host's entitlement grant, which the user may narrow but never widen.
pub struct EntitlementGrant {
    named: Option<Vec<String>>,
    disabled: RefCell<HashSet<String>>,
}

impl EntitlementGrant {
    /// Grant the `named` entitlements, or every one which is not opt-in when
    /// `None`.
    pub fn new(named: Option<Vec<String>>) -> Self {
        Self {
            named,
            disabled: RefCell::default(),
        }
    }

    /// Switch an entitlement on or off, which grants nothing by itself.
    pub fn set_enabled(&self, entitlement: &str, enabled: bool) {
        let mut disabled = self.disabled.borrow_mut();
        if enabled {
            disabled.remove(entitlement);
        } else {
            disabled.insert(entitlement.to_owned());
        }
    }

    /// The granted entitlements of `tools`, in the order they first appear.
    pub fn states(&self, tools: &[Tool]) -> Vec<EntitlementState> {
        entitlements(tools)
            .into_iter()
            .filter(|name| match &self.named {
                Some(named) => named.iter().any(|x| x == name),
                None => !gated_by(tools, name).any(|x| x.opt_in),
            })
            .map(|name| EntitlementState {
                entitlement: name.to_owned(),
                enabled: !self.disabled.borrow().contains(name),
                tools: gated_by(tools, name).map(|x| x.name.clone()).collect(),
            })
            .collect()
    }

    /// The entitlements the host named which gate none of `tools`.
    pub fn unknown(&self, tools: &[Tool]) -> Vec<&str> {
        let known = entitlements(tools);
        self.named
            .iter()
            .flatten()
            .map(String::as_str)
            .filter(|x| !known.contains(x))
            .collect()
    }
}

/// The distinct entitlements `tools` name, in the order they first appear.
pub fn entitlements(tools: &[Tool]) -> Vec<&str> {
    let mut names = vec![];
    for name in tools.iter().filter_map(|x| x.entitlement.as_deref()) {
        if !names.contains(&name) {
            names.push(name);
        }
    }

    names
}

fn gated_by<'a>(tools: &'a [Tool], entitlement: &str) -> impl Iterator<Item = &'a Tool> {
    tools
        .iter()
        .filter(move |x| x.entitlement.as_deref() == Some(entitlement))
}

/// A granted entitlement as the chat header shows it.
#[derive(Clone, PartialEq)]
pub struct EntitlementState {
    pub entitlement: String,
    pub enabled: bool,
    pub tools: Vec<String>,
}

/// What every tool call of one viewer shares, outliving `agentConfig()`.
pub struct ToolState {
    state: js_sys::Object,
    closed: web_sys::AbortController,
}

impl Default for ToolState {
    fn default() -> Self {
        Self {
            state: js_sys::Object::new(),
            closed: web_sys::AbortController::new().unwrap_throw(),
        }
    }
}

impl ToolState {
    /// The object tools keep their own state on.
    pub fn object(&self) -> &JsValue {
        &self.state
    }

    /// Aborts when the viewer is deleted.
    pub fn closed(&self) -> web_sys::AbortSignal {
        self.closed.signal()
    }

    pub fn close(&self) {
        self.closed.abort();
    }
}

impl Drop for ToolState {
    fn drop(&mut self) {
        self.close();
    }
}

/// Per-turn tool context, constructed by the runtime.
pub struct ToolCtx {
    pub bundle: Option<Rc<Result<DocsBundle, String>>>,
    pub entitlements: Vec<EntitlementState>,
    pub state: Rc<ToolState>,
}

impl ToolCtx {
    /// The `docs` bundle, when one is configured and loaded.
    pub fn loaded_bundle(&self) -> Option<&DocsBundle> {
        self.bundle.as_deref().and_then(|x| x.as_ref().ok())
    }

    /// The tools offered to the model for this turn.
    fn offered(&self) -> impl Iterator<Item = &Tool> {
        self.loaded_bundle()
            .into_iter()
            .flat_map(|x| &x.tools)
            .filter(|tool| {
                tool.entitlement.as_ref().is_none_or(|name| {
                    self.entitlements
                        .iter()
                        .any(|x| x.enabled && x.entitlement == *name)
                })
            })
    }
}

/// The tools advertised to the model for this turn.
pub fn tool_definitions(ctx: &ToolCtx) -> Vec<ToolDef<'_>> {
    ctx.offered()
        .map(|x| ToolDef {
            kind: "function",
            function: FunctionDef {
                name: &x.name,
                description: &x.description,
                parameters: x.parameters.clone(),
            },
        })
        .collect()
}

/// Run one tool call. `arguments` is the model's JSON-encoded argument
/// string; all failures (including undecodable arguments and unknown or
/// withheld names — indistinguishable, so no capability leak) surface as
/// `ToolError` for the model to correct. The transcript/CustomEvent
/// `emit` happens HERE, once, for every tool.
pub async fn tool_dispatch(
    elem: &PerspectiveViewerElement,
    ctx: &ToolCtx,
    name: &str,
    arguments: &str,
) -> Result<Value, ToolError> {
    let unknown = || ToolError(format!("Unknown tool `{name}`"));
    let bundle = ctx.loaded_bundle().ok_or_else(unknown)?;
    let tool = ctx.offered().find(|x| x.name == name).ok_or_else(unknown)?;
    let args: Value = if arguments.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(arguments)?
    };

    elem.agent_emit(name, &args);
    let result = tool
        .call(&elem.elem, &bundle.source, &ctx.state, &args)
        .await;

    if let Err(err) = &result {
        elem.presentation.agent.record_tool_error(&format!("{err}"));
    }

    result
}

/// Tool failures are returned to the model as error tool-results so it can
/// self-correct (e.g. a rejected `ViewerConfigUpdate` patch).
#[derive(Debug)]
pub struct ToolError(pub(super) String);

impl std::fmt::Display for ToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ToolError {}

impl From<serde_json::Error> for ToolError {
    fn from(err: serde_json::Error) -> Self {
        Self(format!("{err}"))
    }
}

impl From<JsValue> for ToolError {
    fn from(err: JsValue) -> Self {
        Self(
            err.as_string()
                .or_else(|| {
                    js_sys::Reflect::get(&err, &JsValue::from_str("message"))
                        .ok()
                        .and_then(|x| x.as_string())
                })
                .unwrap_or_else(|| format!("{err:?}")),
        )
    }
}

impl PerspectiveViewerElement {
    /// Record tool activity on the transcript (chat UI) and notify host
    /// listeners (`perspective-agent-tool`).
    fn agent_emit(&self, name: &str, args: &Value) {
        self.presentation.agent.record_tool(name, args);
        let detail: JsValue = json!({ "name": name, "args": args }).to_string().into();
        let event_init = web_sys::CustomEventInit::new();
        event_init.set_bubbles(true);
        event_init.set_detail(&detail);
        if let Ok(event) =
            web_sys::CustomEvent::new_with_event_init_dict("perspective-agent-tool", &event_init)
        {
            let _ = self.elem.dispatch_event(&event);
        }
    }
}
