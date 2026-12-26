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

//! The `agentConfig()` argument's plain data.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

use super::JsOf;

/// The plain-data fields of the `agentConfig()` argument.
#[derive(Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentConfigFields {
    /// Cosmetic label for the chat badge (presets set this).
    pub name: Option<String>,

    /// Full chat-completions endpoint URL, e.g.
    /// `https://api.anthropic.com/v1/chat/completions`.
    pub url: Option<String>,

    /// Extra request headers sent verbatim (e.g. Anthropic's
    /// `anthropic-dangerous-direct-browser-access`).
    pub headers: Option<HashMap<String, String>>,

    /// Sugar for `Authorization: Bearer <apiKey>` — verified accepted by
    /// every supported OpenAI-compat endpoint (incl. Anthropic + Gemini).
    pub api_key: Option<String>,

    /// The model id sent with each request.
    pub model: Option<String>,

    /// Extra context appended to the instructions in `docs`.
    pub system_prompt: Option<String>,

    /// Where the instructions are placed, `"system"` when omitted.
    pub system_role: Option<SystemRole>,

    /// The most model turns per `agentPrompt()`, 16 when omitted.
    pub max_turns: Option<usize>,

    /// The `entitlement`s whose tools the agent is offered, all but those of
    /// `opt_in` tools when omitted.
    pub entitlements: Option<Vec<String>>,
}

/// Where the preamble (plus any `systemPrompt`) is placed in a request.
///
/// Some engines refuse to accept a system message alongside `tools`
/// because they need to own the system prompt themselves — WebLLM's
/// Hermes function-calling rejects the whole request with
/// `CustomSystemPromptError`. [`SystemRole::User`] folds the same text
/// into the conversation's first USER message instead, which those
/// engines accept and which reads identically to the model.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, schemars::JsonSchema)]
#[schemars(rename = "AgentSystemRole")]
#[serde(rename_all = "lowercase")]
pub enum SystemRole {
    #[default]
    System,
    User,
}

/// The `agentConfig()` argument as JSON, without the in-page `engine` only
/// JavaScript can pass.
#[derive(schemars::JsonSchema)]
#[schemars(rename = "AgentConfig")]
pub struct AgentConfigJson {
    #[serde(flatten)]
    pub fields: AgentConfigFields,

    /// The packaged docs asset as a string or parsed object, whose `tools` are
    /// all the agent's tools, keyed by name.
    pub docs: Option<Value>,
}

/// One entry of the corpus `search_docs` searches.
#[derive(Deserialize, schemars::JsonSchema)]
pub struct AgentDocsEntry {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,

    pub text: String,
}

/// The plain-data fields of the packaged docs asset.
#[derive(Deserialize, schemars::JsonSchema)]
pub struct AgentDocsFields {
    /// The agent's instructions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preamble: Option<String>,

    /// The message added to a turn's final model request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nudge: Option<String>,

    /// The corpus `search_docs` searches.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chunks: Option<JsOf<Vec<AgentDocsEntry>>>,
}
