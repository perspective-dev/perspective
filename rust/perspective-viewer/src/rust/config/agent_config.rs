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

use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;

use serde::Deserialize;
use serde_json::Value;

use super::AgentRequestTool;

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

    /// Extra context appended to the agent's built-in instructions.
    pub system_prompt: Option<String>,

    /// Where the instructions are placed, `"system"` when omitted.
    pub system_role: Option<SystemRole>,

    /// The most model turns per `agentPrompt()`, 16 when omitted.
    pub max_turns: Option<usize>,

    /// Access grants limiting the tools the agent is offered, all but
    /// `execute_code` and `read_data` when omitted.
    #[schemars(with = "Option<Vec<Entitlement>>")]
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

/// The `agentConfig()` argument as JSON, without the in-page `engine` and
/// `execute` tools JavaScript alone can pass.
#[derive(schemars::JsonSchema)]
#[schemars(rename = "AgentConfig")]
pub struct AgentConfigJson {
    #[serde(flatten)]
    pub fields: AgentConfigFields,

    /// The packaged docs asset as a string or parsed object, or a list of
    /// `{title?, text}` entries.
    pub docs: Option<Value>,

    /// Host-defined tools offered to the agent alongside its own, keyed by
    /// name.
    pub tools: Option<BTreeMap<String, AgentRequestTool>>,
}

/// Host-grantable access classes (`agentConfig({entitlements})`). A tool
/// whose entitlement is withheld is neither advertised nor dispatchable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, schemars::JsonSchema)]
#[schemars(rename = "AgentEntitlement", rename_all = "snake_case")]
pub enum Entitlement {
    ReadView,
    ConfigureView,
    ManageLayout,
    ReadDocs,
    ExecuteCode,
    #[schemars(skip)]
    HostTools,

    // TODO(texodus): unused
    ReadData,
}

impl Entitlement {
    /// Every entitlement a host can grant by name, in canonical order.
    pub const ALL: [Self; 6] = [
        Self::ReadView,
        Self::ConfigureView,
        Self::ManageLayout,
        Self::ReadDocs,
        Self::ExecuteCode,
        Self::ReadData,
    ];

    /// The default grant: everything except code execution and raw data access.
    pub fn default_set() -> Vec<Self> {
        vec![
            Self::ReadView,
            Self::ConfigureView,
            Self::ManageLayout,
            Self::ReadDocs,
        ]
    }

    /// The `agentConfig({entitlements})` name of this entitlement.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ReadView => "read_view",
            Self::ConfigureView => "configure_view",
            Self::ManageLayout => "manage_layout",
            Self::ReadDocs => "read_docs",
            Self::ExecuteCode => "execute_code",
            Self::HostTools => "host_tools",
            Self::ReadData => "read_data",
        }
    }
}

impl FromStr for Entitlement {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|x| x.as_str() == value)
            .ok_or_else(|| {
                let valid = Self::ALL.map(|x| x.as_str()).join(", ");
                format!("Unknown entitlement `{value}` - valid entitlements: {valid}")
            })
    }
}
