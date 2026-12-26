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

//! The agent's `docs` bundle: its instructions and tools, and the corpus its
//! tools search, resolved from any form `agentConfig({docs})` accepts.

use std::rc::Rc;

use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

use super::tool::Tool;

/// One resolved `docs` source, whose text is empty where the source has none.
pub struct DocsBundle {
    /// The source object, as tools receive it.
    pub source: JsValue,

    pub preamble: String,
    pub nudge: String,
    pub tools: Vec<Tool>,

    /// Why each invalid entry of `tools` was skipped.
    pub skipped: Vec<String>,
}

impl DocsBundle {
    fn from_js(source: JsValue) -> Result<Self, String> {
        let get = |key: &str| js_sys::Reflect::get(&source, &JsValue::from_str(key));
        let text = |key: &str| {
            get(key)
                .map(|x| x.as_string().unwrap_or_default())
                .map_err(js_error)
        };

        let preamble = text("preamble")?;
        let nudge = text("nudge")?;
        let entries = get("tools").map_err(js_error)?;
        let mut tools = vec![];
        let mut skipped = vec![];
        if js_sys::Array::is_array(&entries) {
            return Err("`tools` must be an object keyed by tool name".to_owned());
        }

        if let Some(entries) = entries.dyn_ref::<js_sys::Object>() {
            for entry in js_sys::Object::entries(entries).iter() {
                let entry: js_sys::Array = entry.unchecked_into();
                let name = entry.get(0).as_string().unwrap_or_default();
                match Tool::from_js(name, &entry.get(1)) {
                    Ok(tool) => tools.push(tool),
                    Err(err) => skipped.push(format!("{err}")),
                }
            }
        }

        Ok(Self {
            source,
            preamble,
            nudge,
            tools,
            skipped,
        })
    }
}

/// The lazily-resolved, cached bundle for one configured `docs` source.
/// Owned by `AgentRuntime` (so it persists across `prompt()` calls) and
/// shared with each turn's `ToolCtx`.
pub struct DocsCell {
    source: JsValue,
    cache: async_lock::Mutex<Option<Rc<Result<DocsBundle, String>>>>,
}

impl DocsCell {
    pub fn new(source: JsValue) -> Self {
        Self {
            source,
            cache: async_lock::Mutex::new(None),
        }
    }

    /// The bundle, if it has already loaded, without waiting: [`Self::bundle`]
    /// holds the cache lock for the whole resolve.
    pub fn loaded(&self) -> Option<Rc<Result<DocsBundle, String>>> {
        let cache = self.cache.try_lock()?;
        cache.clone().filter(|x| x.is_ok())
    }

    pub async fn bundle(&self) -> Rc<Result<DocsBundle, String>> {
        let mut cache = self.cache.lock().await;
        if let Some(cached) = &*cache {
            return cached.clone();
        }

        let result = Rc::new(resolve(&self.source).await.and_then(DocsBundle::from_js));
        *cache = Some(result.clone());
        result
    }
}

fn js_error(err: JsValue) -> String {
    err.as_string()
        .or_else(|| {
            js_sys::Reflect::get(&err, &JsValue::from_str("message"))
                .ok()
                .and_then(|x| x.as_string())
        })
        .unwrap_or_else(|| format!("{err:?}"))
}

/// Resolve the `docs` source union to its object.
async fn resolve(source: &JsValue) -> Result<JsValue, String> {
    let value = JsFuture::from(js_sys::Promise::resolve(source))
        .await
        .map_err(js_error)?;

    let text = if let Some(text) = value.as_string() {
        text
    } else if let Some(response) = value.dyn_ref::<web_sys::Response>() {
        if !response.ok() {
            return Err(format!(
                "HTTP {} {}",
                response.status(),
                response.status_text()
            ));
        }

        JsFuture::from(response.text().map_err(js_error)?)
            .await
            .map_err(js_error)?
            .as_string()
            .unwrap_or_default()
    } else if value.is_instance_of::<js_sys::Uint8Array>()
        || value.is_instance_of::<js_sys::ArrayBuffer>()
    {
        let bytes = js_sys::Uint8Array::new(&value).to_vec();
        String::from_utf8(bytes).map_err(|x| format!("Docs source is not UTF-8: {x}"))?
    } else {
        return into_object(value);
    };

    js_sys::JSON::parse(&text)
        .map_err(|x| format!("Invalid docs JSON: {}", js_error(x)))
        .and_then(into_object)
}

fn into_object(value: JsValue) -> Result<JsValue, String> {
    if js_sys::Array::is_array(&value) {
        Err(
            "`docs` must be an object, not an array - pass entries as its `chunks`, beside the \
             `tools` of the packaged bundle"
                .to_owned(),
        )
    } else if value.is_object() {
        Ok(value)
    } else {
        Err("Unsupported `docs` type".to_owned())
    }
}
