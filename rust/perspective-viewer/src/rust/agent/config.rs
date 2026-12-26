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

//! `agentConfig()` parsing. There is no provider abstraction in the core —
//! the client speaks one protocol (OpenAI chat-completions) over primitive
//! connection fields (`url` + `headers` + `apiKey`, or an in-page
//! `engine`), and "providers" are plain JSON presets in the JS package
//! spread into the config (`{...providers.anthropic, apiKey}`).

use std::collections::HashMap;

use perspective_js::utils::{ApiError, ApiResult};
use wasm_bindgen::prelude::*;

use crate::config::{AgentConfigFields, SystemRole};

/// Parsed `viewer.agentConfig({...})` argument.
pub struct AgentConfig {
    pub name: Option<String>,
    pub url: Option<String>,
    pub headers: Option<HashMap<String, String>>,
    pub api_key: Option<String>,
    pub model: Option<String>,
    pub system_prompt: Option<String>,
    pub system_role: SystemRole,
    pub max_turns: Option<usize>,
    pub entitlements: Option<Vec<String>>,
    pub engine: Option<JsValue>,
    pub docs: Option<JsValue>,
}

impl AgentConfig {
    pub fn from_js(config: &JsValue) -> ApiResult<Self> {
        let fields: AgentConfigFields = serde_wasm_bindgen::from_value(config.clone())?;
        let engine = js_sys::Reflect::get(config, &JsValue::from_str("engine"))
            .ok()
            .filter(|x| !x.is_undefined() && !x.is_null());

        let docs = js_sys::Reflect::get(config, &JsValue::from_str("docs"))
            .ok()
            .filter(|x| !x.is_undefined() && !x.is_null() && x.as_bool() != Some(false));

        match (&fields.url, &engine) {
            (Some(_), Some(_)) => {
                return Err(ApiError::from("Pass either `url` or `engine`, not both"));
            },
            (None, None) => {
                return Err(ApiError::from(
                    "Either `url` (a chat-completions endpoint, e.g. a spread provider preset) or \
                     `engine` (an in-page engine object) is required",
                ));
            },
            _ => (),
        }

        Ok(Self {
            name: fields.name,
            url: fields.url,
            headers: fields.headers,
            api_key: fields.api_key,
            model: fields.model,
            system_prompt: fields.system_prompt,
            system_role: fields.system_role.unwrap_or_default(),
            max_turns: fields.max_turns,
            entitlements: fields.entitlements,
            engine,
            docs,
        })
    }

    /// The model id sent on every completion request. Local servers and
    /// in-page engines generally answer with whatever model they have
    /// loaded, so the fallback is a placeholder.
    pub fn model_name(&self) -> &str {
        self.model.as_deref().unwrap_or("default")
    }

    /// Chat-badge text: the preset `name`, else the endpoint host, else
    /// `"engine"`.
    pub fn label_name(&self) -> String {
        if let Some(name) = &self.name {
            return name.clone();
        }

        self.url
            .as_deref()
            .and_then(|x| x.split("//").nth(1))
            .and_then(|x| x.split('/').next())
            .map(str::to_owned)
            .unwrap_or_else(|| "engine".to_owned())
    }
}
