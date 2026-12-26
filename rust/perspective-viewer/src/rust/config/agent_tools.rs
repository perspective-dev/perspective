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
use std::fmt;

use serde::Deserialize;
use serde::de::{self, Deserializer, Unexpected, Visitor};
use serde_json::{Map, Value};

/// An agent tool the viewer runs itself, by fetching a URL built from the
/// model's arguments.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct AgentRequestTool {
    /// What the tool does and returns, the only thing the model knows about it.
    pub description: String,

    /// A JSON Schema with `"type": "object"` for the arguments, sent to the
    /// provider verbatim.
    #[serde(default)]
    #[schemars(extend("x-ts-type" = "Record<string, unknown> | null"))]
    pub parameters: Option<Map<String, Value>>,

    /// The entitlement that grants this tool, which is always offered without
    /// one.
    #[serde(default)]
    pub entitlement: Option<String>,

    /// Whether `entitlement` is only granted when `agentConfig()` names it.
    #[serde(default)]
    pub opt_in: Option<bool>,

    /// How the viewer makes the request.
    pub request: AgentRequest,
}

/// The keys an [`AgentRequest`] accepts, checked by hand because
/// `serde_wasm_bindgen` never reports unknown fields.
pub const AGENT_REQUEST_FIELDS: &[&str] = &[
    "url",
    "method",
    "headers",
    "credentials",
    "select",
    "maxLength",
];

/// How a request tool fetches, and what it returns to the model.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AgentRequest {
    /// An RFC 6570 URL template whose variables are properties of
    /// `parameters`.
    pub url: String,

    /// The HTTP method, `GET` when omitted.
    #[serde(default)]
    pub method: Option<AgentRequestMethod>,

    /// Headers sent verbatim with every request.
    #[serde(default)]
    pub headers: Option<HashMap<String, String>>,

    /// The fetch `credentials` mode, `same-origin` when omitted.
    #[serde(default)]
    pub credentials: Option<AgentRequestCredentials>,

    /// A JSON Pointer selecting the part of a JSON response returned to the
    /// model.
    #[serde(default)]
    pub select: Option<String>,

    /// The most characters of the result returned to the model, 20000 when
    /// omitted, and unlimited when negative.
    #[serde(default, deserialize_with = "max_length")]
    pub max_length: Option<i64>,
}

/// The HTTP method of a request tool; `POST` sends the arguments its URL
/// doesn't use as a JSON body.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum AgentRequestMethod {
    #[default]
    Get,
    Post,
}

/// The fetch `credentials` mode of a request tool.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AgentRequestCredentials {
    Omit,
    #[default]
    SameOrigin,
    Include,
}

struct MaxLength;

impl<'de> Visitor<'de> for MaxLength {
    type Value = Option<i64>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("`maxLength` to be a nonzero integer, negative for unlimited")
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
        if value == 0 {
            Err(E::invalid_value(Unexpected::Signed(value), &self))
        } else {
            Ok(Some(value))
        }
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        i64::try_from(value)
            .map_err(|_| E::invalid_value(Unexpected::Unsigned(value), &self))
            .and_then(|x| self.visit_i64(x))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
        Err(E::invalid_value(Unexpected::Float(value), &self))
    }
}

fn max_length<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<i64>, D::Error> {
    deserializer.deserialize_any(MaxLength)
}
