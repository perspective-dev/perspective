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

use perspective_js::utils::{ApiError, ApiResult};
use serde_json::{Map, Value, json};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

use super::client::AbortGuard;
use super::tools::{ToolError, is_builtin_tool};
use super::url_template::UrlTemplate;
use crate::config::{
    AGENT_REQUEST_FIELDS, AgentRequest, AgentRequestCredentials, AgentRequestMethod,
};

const MAX_NAME_LEN: usize = 64;
const DEFAULT_MAX_LENGTH: usize = 20_000;
const ERROR_BODY_LENGTH: usize = 500;

/// A host-registered agent tool from `agentConfig({tools})`.
pub struct HostTool {
    name: String,
    description: String,
    parameters: Value,
    kind: HostToolKind,
}

enum HostToolKind {
    Execute(js_sys::Function),
    Request(RequestTool),
}

/// A validated `request` tool spec.
struct RequestTool {
    template: UrlTemplate,
    method: AgentRequestMethod,
    headers: Vec<(String, String)>,
    credentials: AgentRequestCredentials,
    select: String,
    max_length: Option<usize>,
    body_keys: Vec<String>,
}

/// The `agentConfig({tools})` set, in registration order.
#[derive(Default)]
pub struct HostTools(Vec<HostTool>);

impl HostTools {
    /// Parse and validate an `agentConfig({tools})` value.
    pub fn from_js(tools: &JsValue) -> ApiResult<Self> {
        if !tools.is_object() || js_sys::Array::is_array(tools) {
            return Err(ApiError::from(
                "`tools` must be an object keyed by tool name",
            ));
        }

        js_sys::Object::entries(tools.unchecked_ref())
            .iter()
            .map(|entry| {
                let entry: js_sys::Array = entry.unchecked_into();
                let name = entry.get(0).as_string().unwrap_or_default();
                HostTool::from_js(name, &entry.get(1))
            })
            .collect::<ApiResult<Vec<_>>>()
            .map(Self)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &HostTool> {
        self.0.iter()
    }
}

impl HostTool {
    fn from_js(name: String, spec: &JsValue) -> ApiResult<Self> {
        validate_name(&name).map_err(ApiError::from)?;
        if !spec.is_object() {
            return Err(ApiError::from(format!(
                "Tool `{name}` must be an object with `description` and `execute` or `request`"
            )));
        }

        let description = js_sys::Reflect::get(spec, &JsValue::from_str("description"))?
            .as_string()
            .ok_or_else(|| {
                ApiError::from(format!("Tool `{name}`: `description` must be a string"))
            })?;

        let execute = js_sys::Reflect::get(spec, &JsValue::from_str("execute"))?;
        let request = js_sys::Reflect::get(spec, &JsValue::from_str("request"))?;
        if is_absent(&execute) == is_absent(&request) {
            return Err(ApiError::from(format!(
                "Tool `{name}` must have exactly one of `execute` or `request`"
            )));
        }

        let execute = if is_absent(&execute) {
            None
        } else {
            Some(execute.dyn_into::<js_sys::Function>().map_err(|_| {
                ApiError::from(format!("Tool `{name}`: `execute` must be a function"))
            })?)
        };

        let parameters = js_sys::Reflect::get(spec, &JsValue::from_str("parameters"))?;
        let parameters = if is_absent(&parameters) {
            json!({ "type": "object", "properties": {} })
        } else {
            to_json(&parameters)
                .filter(|x| x.get("type").and_then(|x| x.as_str()) == Some("object"))
                .ok_or_else(|| {
                    ApiError::from(format!(
                        "Tool `{name}`: `parameters` must be a JSON Schema object with `\"type\": \
                         \"object\"`"
                    ))
                })?
        };

        let kind = match execute {
            Some(execute) => HostToolKind::Execute(execute),
            None => HostToolKind::Request(
                RequestTool::from_js(&request, &parameters)
                    .map_err(|err| ApiError::from(format!("Tool `{name}`: {err}")))?,
            ),
        };

        Ok(Self {
            name,
            description,
            parameters,
            kind,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn parameters(&self) -> &Value {
        &self.parameters
    }

    /// Run the tool, aborting its `execute` signal or its fetch if this future
    /// is dropped before it settles.
    pub async fn call(&self, viewer: &JsValue, args: &Value) -> Result<Value, ToolError> {
        match &self.kind {
            HostToolKind::Execute(execute) => self.execute(execute, viewer, args).await,
            HostToolKind::Request(request) => request.call(args).await,
        }
    }

    async fn execute(
        &self,
        execute: &js_sys::Function,
        viewer: &JsValue,
        args: &Value,
    ) -> Result<Value, ToolError> {
        let controller = web_sys::AbortController::new()?;
        let _guard = AbortGuard(controller.clone());
        let context = js_sys::Object::new();
        js_sys::Reflect::set(&context, &JsValue::from_str("signal"), &controller.signal())?;
        js_sys::Reflect::set(&context, &JsValue::from_str("viewer"), viewer)?;
        let args = js_sys::JSON::parse(&args.to_string())?;
        let result = execute.call2(&JsValue::UNDEFINED, &args, &context)?;
        let result = JsFuture::from(js_sys::Promise::resolve(&result)).await?;
        if result.is_undefined() {
            return Ok(Value::Null);
        }

        to_json(&result).ok_or_else(|| {
            ToolError(format!(
                "Tool `{}` returned a value that is not JSON-serializable",
                self.name
            ))
        })
    }
}

impl RequestTool {
    fn from_js(request: &JsValue, parameters: &Value) -> Result<Self, String> {
        let unknown = request.dyn_ref::<js_sys::Object>().and_then(|obj| {
            js_sys::Object::keys(obj)
                .iter()
                .filter_map(|key| key.as_string())
                .find(|key| !AGENT_REQUEST_FIELDS.contains(&key.as_str()))
        });

        let spec: AgentRequest = match unknown {
            Some(field) => Err(
                <serde_wasm_bindgen::Error as serde::de::Error>::unknown_field(
                    &field,
                    AGENT_REQUEST_FIELDS,
                ),
            ),
            None => serde_wasm_bindgen::from_value(request.clone()),
        }
        .map_err(|err| {
            format!(
                "invalid `request` - {}",
                ToolError::from(JsValue::from(err))
            )
        })?;

        let template = UrlTemplate::parse(&spec.url)?;
        let properties = parameters
            .get("properties")
            .and_then(Value::as_object)
            .map(|x| x.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default();

        if let Some(variable) = template
            .variables()
            .find(|x| !properties.iter().any(|p| p == x))
        {
            return Err(format!(
                "`url` variable `{variable}` is not a property in `parameters`"
            ));
        }

        let method = spec.method.unwrap_or_default();
        let body_keys = properties
            .into_iter()
            .filter(|x| !template.variables().any(|v| v == x))
            .collect::<Vec<_>>();

        if let (AgentRequestMethod::Get, Some(property)) = (method, body_keys.first()) {
            return Err(format!(
                "property `{property}` in `parameters` is not in `url`, so a `GET` request would \
                 never send it"
            ));
        }

        let select = spec.select.unwrap_or_default();
        if !select.is_empty() && !select.starts_with('/') {
            return Err(format!(
                "`select` must be a JSON Pointer, empty or starting with `/`, not `{select}`"
            ));
        }

        let max_length = match spec.max_length {
            None => Some(DEFAULT_MAX_LENGTH),
            Some(x) if x < 0 => None,
            Some(x) => Some(usize::try_from(x).unwrap_or(usize::MAX)),
        };

        Ok(Self {
            template,
            method,
            headers: spec.headers.unwrap_or_default().into_iter().collect(),
            credentials: spec.credentials.unwrap_or_default(),
            select,
            max_length,
            body_keys,
        })
    }

    async fn call(&self, args: &Value) -> Result<Value, ToolError> {
        let args = args
            .as_object()
            .ok_or_else(|| ToolError("Arguments must be a JSON object".to_owned()))?;

        let url = self.template.expand(args).map_err(ToolError)?;
        let controller = web_sys::AbortController::new()?;
        let _guard = AbortGuard(controller.clone());
        let headers = web_sys::Headers::new()?;
        for (name, value) in &self.headers {
            headers.append(name, value)?;
        }

        let init = web_sys::RequestInit::new();
        init.set_signal(Some(&controller.signal()));
        init.set_credentials(match self.credentials {
            AgentRequestCredentials::Omit => web_sys::RequestCredentials::Omit,
            AgentRequestCredentials::SameOrigin => web_sys::RequestCredentials::SameOrigin,
            AgentRequestCredentials::Include => web_sys::RequestCredentials::Include,
        });

        match self.method {
            AgentRequestMethod::Get => init.set_method("GET"),
            AgentRequestMethod::Post => {
                let body = self
                    .body_keys
                    .iter()
                    .filter_map(|key| Some((key.clone(), args.get(key)?.clone())))
                    .collect::<Map<_, _>>();

                headers.set("content-type", "application/json")?;
                init.set_method("POST");
                init.set_body(&JsValue::from_str(&Value::Object(body).to_string()));
            },
        }

        init.set_headers(&headers);
        let request = web_sys::Request::new_with_str_and_init(&url, &init)?;
        let window = web_sys::window().ok_or_else(|| ToolError("No `window`".to_owned()))?;
        let response: web_sys::Response = JsFuture::from(window.fetch_with_request(&request))
            .await
            .map_err(|err| ToolError(format!("Request failed: {}", ToolError::from(err))))?
            .unchecked_into();

        let text = JsFuture::from(response.text()?)
            .await?
            .as_string()
            .unwrap_or_default();

        if !response.ok() {
            let status = match response.status_text() {
                x if x.is_empty() => response.status().to_string(),
                x => format!("{} {x}", response.status()),
            };

            return Err(ToolError(format!(
                "HTTP {status}: {}",
                text.chars().take(ERROR_BODY_LENGTH).collect::<String>()
            )));
        }

        let content_type = response
            .headers()
            .get("content-type")?
            .unwrap_or_default()
            .to_ascii_lowercase();

        let mime = content_type.split(';').next().unwrap_or_default().trim();
        let result = if mime == "application/json" || mime.ends_with("+json") {
            let json: Value = serde_json::from_str(&text)
                .map_err(|err| ToolError(format!("The response is not valid JSON: {err}")))?;

            json.pointer(&self.select)
                .cloned()
                .ok_or_else(|| ToolError(format!("`{}` is not in the response", self.select)))?
        } else if self.select.is_empty() {
            Value::String(text)
        } else {
            return Err(ToolError(format!(
                "`select` needs a JSON response, not `{mime}`"
            )));
        };

        Ok(self.truncate(result))
    }

    fn truncate(&self, result: Value) -> Value {
        let Some(max_length) = self.max_length else {
            return result;
        };

        let text = match &result {
            Value::String(text) => text.clone(),
            value => value.to_string(),
        };

        let length = text.chars().count();
        if length <= max_length {
            return result;
        }

        json!({
            "truncated": true,
            "length": length,
            "content": text.chars().take(max_length).collect::<String>(),
        })
    }
}

fn is_absent(value: &JsValue) -> bool {
    value.is_undefined() || value.is_null()
}

fn to_json(value: &JsValue) -> Option<Value> {
    let json = js_sys::JSON::stringify(value).ok().map(JsValue::from)?;
    serde_json::from_str(&json.as_string()?).ok()
}

fn validate_name(name: &str) -> Result<(), String> {
    let legal = !name.is_empty()
        && name.len() <= MAX_NAME_LEN
        && name
            .chars()
            .all(|x| x.is_ascii_alphanumeric() || x == '_' || x == '-');

    if !legal {
        Err(format!(
            "Invalid tool name `{name}` - names are 1-{MAX_NAME_LEN} letters, digits, `_` or `-`"
        ))
    } else if is_builtin_tool(name) {
        Err(format!(
            "Tool name `{name}` is reserved by a built-in agent tool"
        ))
    } else {
        Ok(())
    }
}
