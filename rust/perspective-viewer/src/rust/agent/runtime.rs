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

use std::cell::Cell;
use std::rc::Rc;

use perspective_js::utils::{ApiError, ApiResult};
use wasm_bindgen::prelude::*;

use super::client::{AgentTransport, ChatMessage, OnDelta, run_turn};
use super::config::AgentConfig;
use super::docs::{DocsBundle, DocsCell};
use super::tools::{EntitlementGrant, EntitlementState, ToolCtx, entitlements};
use crate::config::SystemRole;
use crate::custom_elements::viewer::PerspectiveViewerElement;

/// The model-request budget per `prompt()` call — schema lookup + a few
/// config patches + expression iteration fit comfortably; overridable via
/// config `maxTurns`.
const DEFAULT_MAX_TURNS: usize = 16;

/// One configured agent: connection + conversation history + the tool
/// handle.
/// Owned by the element; created by `agentConfig()` and shared by every
/// `prompt()` call. The history `Mutex` serializes concurrent prompts.
pub struct AgentRuntime {
    config: AgentConfig,
    transport: AgentTransport,
    grant: EntitlementGrant,
    history: async_lock::Mutex<Vec<ChatMessage>>,
    elem: PerspectiveViewerElement,
    docs: Option<Rc<DocsCell>>,

    /// Whether the chat panel has requested a deferred `docs`.
    docs_requested: Cell<bool>,

    /// Whether `docs` has loaded and been checked for what is missing.
    docs_checked: Cell<bool>,
}

/// How a turn ended without an answer.
pub enum TurnError {
    /// The conversation awaits no response, so there is no turn to retry.
    Settled,

    /// The turn failed with its messages committed, so it can be retried.
    Failed(ApiError),
}

impl AgentRuntime {
    pub fn new(config: &JsValue, elem: PerspectiveViewerElement) -> ApiResult<Self> {
        let config = AgentConfig::from_js(config)?;
        let transport = Self::transport(&config)?;
        let grant = EntitlementGrant::new(config.entitlements.clone());
        let docs = config.docs.clone().map(|x| Rc::new(DocsCell::new(x)));
        Ok(Self {
            config,
            transport,
            grant,
            history: async_lock::Mutex::new(vec![]),
            elem,
            docs,
            docs_requested: Cell::default(),
            docs_checked: Cell::default(),
        })
    }

    /// Run one conversational turn for `prompt`, or retry the failed turn
    /// when `None`, committing its messages to history unless aborted.
    pub async fn prompt(
        &self,
        prompt: Option<String>,
        on_delta: OnDelta<'_>,
    ) -> Result<String, TurnError> {
        let mut history = self.history.lock().await;
        if prompt.is_none()
            && !matches!(
                history.last(),
                Some(ChatMessage::User { .. } | ChatMessage::Tool { .. })
            )
        {
            return Err(TurnError::Settled);
        }

        if self.has_deferred_docs()
            && let Err(err) = self.load_docs().await
        {
            history.extend(prompt.map(|content| ChatMessage::User { content }));
            return Err(TurnError::Failed(err));
        }

        // Resolve the docs metadata bundle BEFORE the first request so the
        // turn's preamble and tool definitions are the bundle's
        // deterministically. A failed load which already rejected
        // `agentConfig()` does not abort the turn, which runs without
        // instructions or tools.
        let bundle = match &self.docs {
            Some(docs) => Some(docs.bundle().await),
            None => None,
        };

        let ctx = ToolCtx {
            entitlements: self.states(bundle.as_deref()),
            bundle,
            state: self.elem.presentation.agent.tool_state(),
        };

        // The preamble is a SYSTEM message by default, but some engines
        // reject one outright when `tools` is present because they need
        // to own the system prompt (WebLLM's Hermes function calling
        // throws `CustomSystemPromptError` on ANY system message, then
        // substitutes its own carrying the tool definitions). Those
        // configure `systemRole: "user"`, which folds the same text into
        // the conversation's opening user turn — sent once, then carried
        // by history like any other message, which is why nothing is
        // stripped on commit below.
        let preamble = self.preamble(&ctx);
        let mut messages = Vec::with_capacity(history.len() + 2);
        let preamble_len = match self.config.system_role {
            SystemRole::System if !preamble.is_empty() => {
                messages.push(ChatMessage::System {
                    content: preamble.clone(),
                });

                1
            },
            _ => 0,
        };

        messages.extend(history.iter().cloned());
        if let Some(prompt) = prompt {
            messages.push(ChatMessage::User { content: prompt });
        }

        if self.config.system_role == SystemRole::User
            && !preamble.is_empty()
            && let Some(ChatMessage::User { content }) = messages.first_mut()
            && !content.starts_with(&preamble)
        {
            *content = format!("{preamble}\n\n{content}");
        }

        let result = run_turn(
            &self.transport,
            self.config.model_name(),
            self.config.max_turns.unwrap_or(DEFAULT_MAX_TURNS),
            &self.elem,
            &ctx,
            &mut messages,
            self.config.system_role,
            on_delta,
        )
        .await;

        *history = messages.split_off(preamble_len);
        result.map_err(TurnError::Failed)
    }

    /// Whether `docs` is a function, to be called when first needed.
    pub fn has_deferred_docs(&self) -> bool {
        self.docs.as_ref().is_some_and(|x| x.is_deferred())
    }

    /// Whether the chat panel should load a deferred `docs`, which is `true`
    /// once.
    pub fn request_docs(&self) -> bool {
        self.has_deferred_docs() && !self.docs_requested.replace(true)
    }

    /// Resolve the `docs` source, and warn about what is missing from it.
    pub async fn load_docs(&self) -> ApiResult<()> {
        const USE_BUNDLE: &str = "Pass the `dist/docs/perspective-docs.json` bundle from this \
                                  version of `@perspective-dev/viewer` as `docs`.";

        let Some(docs) = &self.docs else {
            warn(&format!(
                "`agentConfig()` was called without `docs`, so the agent runs without \
                 instructions or tools. {USE_BUNDLE}"
            ));

            return Ok(());
        };

        let bundle = docs.bundle().await;
        let bundle = bundle
            .as_ref()
            .as_ref()
            .map_err(|err| ApiError::from(format!("Failed to load `docs`: {err}")))?;

        if self.docs_checked.replace(true) {
            return Ok(());
        }

        for err in &bundle.skipped {
            warn(&format!("Skipped an agent tool in `docs`: {err}"));
        }

        if bundle.tools.is_empty() {
            warn(&format!(
                "The `docs` passed to `agentConfig()` have no tools, so the agent can only chat. \
                 {USE_BUNDLE}"
            ));
        }

        let unknown = self.grant.unknown(&bundle.tools);
        if !unknown.is_empty() {
            warn(&format!(
                "`agentConfig()` was given entitlements which no tool in `docs` names: {} - \
                 available entitlements: {}",
                unknown.join(", "),
                entitlements(&bundle.tools).join(", ")
            ));
        }

        Ok(())
    }

    /// Whether a `docs` source is configured and has loaded successfully.
    pub fn docs_loaded(&self) -> bool {
        self.docs.as_ref().is_some_and(|x| x.loaded().is_some())
    }

    /// Clear the conversation history.
    pub async fn reset(&self) {
        self.history.lock().await.clear();
    }

    /// The user-toggleable entitlements of the host's grant.
    pub fn entitlements(&self) -> Vec<EntitlementState> {
        let bundle = self.docs.as_ref().and_then(|x| x.loaded());
        self.states(bundle.as_deref())
    }

    fn states(&self, bundle: Option<&Result<DocsBundle, String>>) -> Vec<EntitlementState> {
        match bundle {
            Some(Ok(bundle)) => self.grant.states(&bundle.tools),
            _ => vec![],
        }
    }

    /// Enable or disable a granted entitlement from the next turn on.
    pub fn set_entitlement(&self, entitlement: &str, enabled: bool) {
        self.grant.set_enabled(entitlement, enabled);
    }

    /// Connection/model badge text, e.g. `"anthropic · claude-haiku-4-5"`.
    pub fn label(&self) -> String {
        format!(
            "{} · {}",
            self.config.label_name(),
            self.config.model_name()
        )
    }

    /// Connection fields → transport. `url` XOR `engine` was validated at
    /// configuration; `apiKey` is Bearer sugar and `headers` pass verbatim.
    fn transport(config: &AgentConfig) -> ApiResult<AgentTransport> {
        if let Some(engine) = &config.engine {
            return Ok(AgentTransport::Engine(engine.clone()));
        }

        let url = config
            .url
            .clone()
            .ok_or_else(|| ApiError::from("`url` or `engine` is required"))?;

        let mut headers = config
            .headers
            .clone()
            .map(|x| x.into_iter().collect::<Vec<_>>())
            .unwrap_or_default();

        if let Some(key) = &config.api_key {
            headers.push(("authorization".to_owned(), format!("Bearer {key}")));
        }

        Ok(AgentTransport::Fetch { url, headers })
    }

    fn preamble(&self, ctx: &ToolCtx) -> String {
        [
            ctx.loaded_bundle().map(|x| x.preamble.trim_end()),
            self.config.system_prompt.as_deref(),
        ]
        .into_iter()
        .flatten()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
    }
}

fn warn(message: &str) {
    web_sys::console::warn_1(&message.into());
}
