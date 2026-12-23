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

use std::cell::OnceCell;

use perspective_js::utils::{ApiError, ApiResult};
use serde_json::{Map, Value, json};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

use super::client::AbortGuard;
use super::tools::{ToolError, ToolState};
use super::url_template::UrlTemplate;
use crate::config::{
    AGENT_REQUEST_FIELDS, AgentRequest, AgentRequestCredentials, AgentRequestMethod,
};

const MAX_NAME_LEN: usize = 64;
const DEFAULT_MAX_LENGTH: usize = 20_000;
const ERROR_BODY_LENGTH: usize = 500;

#[wasm_bindgen(inline_js = r#"
    export async function import_execute(source) {
        const blob = new Blob([source], { type: "text/javascript" });
        const url = URL.createObjectURL(blob);
        try {
            const module = await import(/* webpackIgnore: true */ /* @vite-ignore */ url);
            return module.default;
        } finally {
            URL.revokeObjectURL(url);
        }
    }
"#)]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn import_execute(source: &str) -> Result<JsValue, JsValue>;
}

/// One agent tool from a `docs` bundle's `tools`.
pub struct Tool {
    pub name: String,
    pub description: String,
    pub parameters: Value,

    /// The entitlement that grants this tool, which is always offered without
    /// one.
    pub entitlement: Option<String>,

    /// Whether the entitlement is only granted by name.
    pub opt_in: bool,

    kind: ToolKind,
}

enum ToolKind {
    Execute(js_sys::Function),
    Module(ModuleTool),
    Request(RequestTool),
}

/// An `execute` given as the source of an ES module, imported on first call.
struct ModuleTool {
    source: String,
    execute: OnceCell<js_sys::Function>,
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

impl Tool {
    /// Parse and validate one `tools` entry.
    pub fn from_js(name: String, spec: &JsValue) -> ApiResult<Self> {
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

        let entitlement = js_sys::Reflect::get(spec, &JsValue::from_str("entitlement"))?;
        if !is_absent(&entitlement) && !entitlement.is_string() {
            return Err(ApiError::from(format!(
                "Tool `{name}`: `entitlement` must be a string"
            )));
        }

        let opt_in = js_sys::Reflect::get(spec, &JsValue::from_str("opt_in"))?.is_truthy();
        let kind = if is_absent(&execute) {
            ToolKind::Request(
                RequestTool::from_js(&request, &parameters)
                    .map_err(|err| ApiError::from(format!("Tool `{name}`: {err}")))?,
            )
        } else if let Some(source) = execute.as_string() {
            ToolKind::Module(ModuleTool {
                source,
                execute: OnceCell::new(),
            })
        } else {
            ToolKind::Execute(execute.dyn_into().map_err(|_| {
                ApiError::from(format!(
                    "Tool `{name}`: `execute` must be a function or the source of a module that \
                     exports one"
                ))
            })?)
        };

        Ok(Self {
            name,
            description,
            parameters,
            entitlement: entitlement.as_string(),
            opt_in,
            kind,
        })
    }

    /// Run the tool, aborting its `execute` signal or its fetch if this future
    /// is dropped before it settles.
    pub async fn call(
        &self,
        viewer: &JsValue,
        docs: &JsValue,
        state: &ToolState,
        args: &Value,
    ) -> Result<Value, ToolError> {
        let execute = match &self.kind {
            ToolKind::Execute(execute) => execute,
            ToolKind::Module(module) => module.load().await?,
            ToolKind::Request(request) => return request.call(args).await,
        };

        check_arguments(&self.parameters, args).map_err(ToolError)?;
        let controller = web_sys::AbortController::new()?;
        let _guard = AbortGuard(controller.clone());
        let context = js_sys::Object::new();
        for (key, value) in [
            ("signal", &JsValue::from(controller.signal())),
            ("viewer", viewer),
            ("docs", docs),
            ("state", state.object()),
            ("closed", &JsValue::from(state.closed())),
        ] {
            js_sys::Reflect::set(&context, &JsValue::from_str(key), value)?;
        }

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

impl ModuleTool {
    async fn load(&self) -> Result<&js_sys::Function, ToolError> {
        if let Some(execute) = self.execute.get() {
            return Ok(execute);
        }

        let execute = import_execute(&self.source)
            .await
            .map_err(|err| {
                ToolError(format!(
                    "The tool's code did not load - the host page's Content-Security-Policy may \
                     forbid `blob:` scripts: {}",
                    ToolError::from(err)
                ))
            })?
            .dyn_into::<js_sys::Function>()
            .map_err(|_| ToolError("The tool's code does not export a function".to_owned()))?;

        Ok(self.execute.get_or_init(|| execute))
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
    } else {
        Ok(())
    }
}

/// Check that `args` has every required property of `parameters`, and that
/// each one present has its declared `type`.
fn check_arguments(parameters: &Value, args: &Value) -> Result<(), String> {
    let args = args
        .as_object()
        .ok_or_else(|| "Arguments must be a JSON object".to_owned())?;

    let required = parameters["required"].as_array().into_iter().flatten();
    for name in required.filter_map(Value::as_str) {
        if args.get(name).is_none_or(Value::is_null) {
            return Err(format!("Missing argument `{name}`"));
        }
    }

    for (name, value) in args.iter().filter(|(_, x)| !x.is_null()) {
        let types = match &parameters["properties"][name]["type"] {
            Value::String(x) => vec![x.as_str()],
            Value::Array(xs) => xs.iter().filter_map(Value::as_str).collect(),
            _ => continue,
        };

        if !types.iter().any(|x| has_type(value, x)) {
            return Err(format!(
                "Argument `{name}` must be of type {}, not `{value}`",
                types.join(" or ")
            ));
        }
    }

    Ok(())
}

fn has_type(value: &Value, name: &str) -> bool {
    match name {
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "number" => value.is_number(),
        "integer" => value.as_f64().is_some_and(|x| x.fract() == 0.0),
        "object" => value.is_object(),
        "array" => value.is_array(),
        "null" => value.is_null(),
        _ => true,
    }
}
