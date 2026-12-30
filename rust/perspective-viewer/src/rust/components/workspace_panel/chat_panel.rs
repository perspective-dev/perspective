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

//! The chat sidebar tab (feature `llm-agent`) — a pure VIEW over
//! [`AgentSlot`]: all conversation state lives on the slot so this component
//! can unmount (tab switch, settings close) without losing the transcript or
//! interrupting a running turn.

use std::cell::Cell;
use std::rc::Rc;

use perspective_ui::{
    Dyn, NodeRef, Scope, State, View, after_commit, component, foreign, html, untracked,
};
use web_sys::{Element, Event, HtmlTextAreaElement, KeyboardEvent, MouseEvent};

use crate::agent::{AgentSlot, ChatEntry, EntitlementState};
use crate::ui::form::mirrored_textarea::{MirroredTextarea, set_mirror};
use crate::ui::markdown_fragment;
use crate::utils::AddListener;

/// The agent's state as of its last update.
#[derive(Clone, PartialEq)]
struct Chat {
    transcript: Vec<ChatEntry>,
    pending: Option<(String, String)>,
    busy: bool,
    entitlements: Vec<EntitlementState>,
    label: Option<String>,
    docs_loaded: bool,
}

impl Chat {
    fn read(agent: &AgentSlot) -> Rc<Self> {
        Rc::new(Self {
            transcript: agent.transcript(),
            pending: agent.pending(),
            busy: agent.is_busy(),
            entitlements: agent.entitlements(),
            label: agent.label(),
            docs_loaded: agent.docs_loaded(),
        })
    }
}

fn markdown(text: &str) -> View {
    foreign(&markdown_fragment(text))
}

/// Pin the element to its end while the reader is there.
fn follow_tail(elem: &NodeRef, pinned: &Rc<Cell<bool>>) {
    if pinned.get()
        && let Some(elem) = elem.cast::<Element>()
    {
        elem.set_scroll_top(elem.scroll_height() as f64);
    }
}

fn track_tail(elem: &NodeRef, pinned: &Rc<Cell<bool>>, slack: f64) {
    if let Some(elem) = elem.cast::<Element>() {
        let gap = elem.scroll_height() as f64 - elem.scroll_top() - elem.client_height() as f64;
        pinned.set(gap < slack);
    }
}

#[component]
pub fn ChatPanel(agent: AgentSlot) -> View {
    let scope = Scope::current();
    let chat = scope.state(Chat::read(&agent));
    let sub = agent.on_update.add_listener({
        let agent = agent.clone();
        let chat = chat.clone();
        move |()| chat.set(Chat::read(&agent))
    });

    scope.on_cleanup(move || drop(sub));
    let log = NodeRef::default();
    let pinned = Rc::new(Cell::new(true));
    let transcript = chat.clone();
    let tail = chat.clone();
    let header = chat.clone();
    let input = chat.clone();
    let badge = chat.clone();
    let view = {
        let agent = agent.clone();
        let on_scroll = {
            let log = log.clone();
            let pinned = pinned.clone();
            move |_: Event| track_tail(&log, &pinned, 30.)
        };

        let log = log.clone();
        html! {
            <div id="chat_panel">
                <ChatHeader
                    agent={agent.clone()}
                    chat={header}
                />
                <div
                    id="chat_log"
                    ref={log}
                    onscroll={on_scroll}
                    class="scrollable"
                >
                    for index in 0..transcript.value().transcript.len() {
                        <ChatMessage chat={transcript.clone()} index={index} />
                    }
                    if tail.value().pending.as_ref().is_some_and(|(x, y)| {
                        !x.is_empty() || !y.is_empty()
                    }) {
                        <ChatStreaming chat={tail.clone()} />
                    } else if tail.value().busy {
                        <div class="chat-message chat-assistant chat-pending">
                            <span />
                            <span />
                            <span />
                        </div>
                    } else if matches!(tail.value().transcript.last(), Some(ChatEntry::Error(_))) {
                        <button
                            id="chat_retry_button"
                            onclick={
                                let agent = agent.clone();
                                move |_: MouseEvent| {
                                    let agent = agent.clone();
                                    wasm_bindgen_futures::spawn_local(async move {
                                        let _ = agent.retry().await;
                                    });
                                }
                            }
                        />
                    }
                </div>
                <ChatInput
                    agent={agent.clone()}
                    busy={move || input.value().busy}
                />
                <div id="chat_badge">
                    <span id="chat_badge_label">
                        { badge.value().label.clone().unwrap_or_default() }
                    </span>
                    <span id="chat_docs_status" data-loaded={badge.value().docs_loaded.to_string()} />
                </div>
            </div>
        }
    };

    scope.effect(move || {
        chat.value();
        let agent = agent.clone();
        let log = log.clone();
        let pinned = pinned.clone();
        after_commit(move || {
            follow_tail(&log, &pinned);
            untracked(|| agent.request_docs());
        });
    });

    view
}

#[component]
fn ChatMessage(chat: State<Rc<Chat>>, index: usize) -> View {
    html! {
        match chat.value().transcript.get(index).cloned() {
            Some(ChatEntry::User(text)) => {
                <div class="chat-message chat-user">{ text.trim().to_owned() }</div>
            }
            Some(ChatEntry::Assistant { text, reasoning }) => {
                <div class="chat-message chat-assistant">
                    if let Some(reasoning) = reasoning.clone() {
                        <ChatReasoning
                            reasoning={move || reasoning.clone()}
                            open={move || false}
                        />
                    }
                    {..markdown(&text)}
                </div>
            }
            Some(ChatEntry::Tool { name, args, error }) => {
                <div
                    class={if error.is_some() {
                        "chat-tool-chip chat-tool-chip-error"
                    } else {
                        "chat-tool-chip"
                    }}
                    title={match &error {
                        Some(err) => format!("{err}\n\n{args}"),
                        None => args,
                    }}
                >
                    { name }
                </div>
            }
            Some(ChatEntry::Error(text)) => {
                <div class="chat-message chat-error">{ text }</div>
            }
            Some(ChatEntry::Stopped) => {
                <div class="chat-message chat-error">"Stopped"</div>
            }
            None => {}
        }
    }
}

/// The in-flight turn: reasoning is open while it is the only signal, and
/// collapses once answer text starts.
#[component]
fn ChatStreaming(chat: State<Rc<Chat>>) -> View {
    let pending = Dyn::new(move || chat.value().pending.clone().unwrap_or_default());
    let text = pending.clone();
    let reasoning = pending;
    html! {
        <div class="chat-message chat-assistant chat-streaming">
            if !reasoning.get().1.is_empty() {
                <ChatReasoning
                    reasoning={
                        let reasoning = reasoning.clone();
                        move || reasoning.get().1
                    }
                    open={
                        let reasoning = reasoning.clone();
                        move || reasoning.get().0.is_empty()
                    }
                />
            }
            match text.get().0 {
                text => {
                    {..markdown(&text)}
                }
            }
        </div>
    }
}

/// A reasoning-model's "thinking" text: a collapsible block whose capped body
/// follows its tail while the reader is there.
#[component]
fn ChatReasoning(reasoning: Dyn<String>, open: Dyn<bool>) -> View {
    let scope = Scope::current();
    let body = NodeRef::default();
    let pinned = Rc::new(Cell::new(true));
    let seen = Cell::new(None::<usize>);
    let text = reasoning.clone();
    let view = {
        let on_scroll = {
            let body = body.clone();
            let pinned = pinned.clone();
            move |_: Event| track_tail(&body, &pinned, 24.)
        };

        let body = body.clone();
        html! {
            <details open={open.get().then_some("open")} class={"chat-reasoning"}>
                <summary />
                <div
                    ref={body}
                    onscroll={on_scroll}
                    class="chat-reasoning-body scrollable"
                >
                    { text.get() }
                </div>
            </details>
        }
    };

    scope.effect(move || {
        let len = reasoning.get().len();
        let grew = seen.replace(Some(len)).is_some_and(|seen| len > seen);
        if grew {
            let body = body.clone();
            let pinned = pinned.clone();
            after_commit(move || follow_tail(&body, &pinned));
        }
    });

    view
}

/// The theme's label for an entitlement, or its own name where there is none.
fn label_style(entitlement: &str) -> String {
    let name = entitlement.replace('_', "-");
    format!(
        "--chat-entitlement--content:var(--psp-label--chat-entitlement--{name}--content,\
         attr(data-entitlement))"
    )
}

fn entitlement_names(chat: &State<Rc<Chat>>) -> Vec<String> {
    let chat = chat.value();
    chat.entitlements
        .iter()
        .map(|x| x.entitlement.clone())
        .collect()
}

#[component]
fn ChatHeader(agent: AgentSlot, chat: State<Rc<Chat>>) -> View {
    let names = chat.clone();
    let reset = chat.clone();
    let find = Dyn::new(move || chat.value());
    let state = move |find: &Dyn<Rc<Chat>>, name: &str| {
        find.get()
            .entitlements
            .iter()
            .find(|x| x.entitlement == name)
            .cloned()
    };

    html! {
        <div id="chat_header" class="sidebar-controls">
            for name in entitlement_names(&names) {
                <button
                    style={label_style(&name)}
                    data-entitlement={name.clone()}
                    aria-pressed={state(&find, &name).is_some_and(|x| x.enabled).to_string()}
                    title={state(&find, &name).map(|x| x.tools.join(", "))}
                    onclick={
                        let agent = agent.clone();
                        let find = find.clone();
                        move |_: MouseEvent| {
                            let enabled =
                                untracked(|| state(&find, &name)).is_some_and(|x| x.enabled);

                            agent.set_entitlement(&name, !enabled)
                        }
                    }
                    disabled={find.get().busy.then_some("disabled")}
                    class={"chat-entitlement"}
                />
            }
            <button
                id="chat_reset_button"
                onclick={
                    let agent = agent.clone();
                    move |_: MouseEvent| {
                        let agent = agent.clone();
                        wasm_bindgen_futures::spawn_local(async move { agent.reset().await });
                    }
                }
                disabled={
                    let chat = reset.value();
                    (chat.busy || chat.transcript.is_empty()).then_some("disabled")
                }
            />
        </div>
    }
}

/// The prompt input, which grows with its text.
#[component]
fn ChatInput(agent: AgentSlot, busy: Dyn<bool>) -> View {
    let scope = Scope::current();

    let text = scope.state(String::new());
    let input = NodeRef::default();
    let mirror = NodeRef::default();
    let submit: Rc<dyn Fn()> = Rc::new({
        let agent = agent.clone();
        let input = input.clone();
        let text = text.clone();
        move || {
            if agent.is_busy() {
                return;
            }

            if let Some(elem) = input.cast::<HtmlTextAreaElement>() {
                let prompt = elem.value().trim().to_owned();
                if prompt.is_empty() {
                    return;
                }

                elem.set_value("");
                text.set(String::new());
                let agent = agent.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let _ = agent.run_prompt(prompt).await;
                });
            }
        }
    });

    let on_keydown: Rc<dyn Fn(KeyboardEvent)> = Rc::new({
        let submit = submit.clone();
        move |event: KeyboardEvent| {
            if event.key() == "Enter" && !event.shift_key() {
                event.prevent_default();
                submit();
            }
        }
    });

    let on_input: Rc<dyn Fn(web_sys::InputEvent)> = Rc::new({
        let input = input.clone();
        let text = text.clone();
        move |_| {
            if let Some(elem) = input.cast::<HtmlTextAreaElement>() {
                text.set(elem.value());
            }
        }
    });

    let empty = text.clone();
    let disabled = busy.clone();
    let view = {
        let mirror = mirror.clone();
        html! {
            <div id="chat_input_row">
                <div id="chat_input_scroll" class="scrollable">
                    <MirroredTextarea
                        id="chat_input"
                        class={move || "chat-input-box".to_owned()}
                        mirror_ref={mirror}
                        is_empty={move || empty.value().is_empty()}
                        textarea_ref={input}
                        placeholder="Ask about your data\u{2026}"
                        disabled={disabled}
                        onkeydown={on_keydown.clone()}
                        oninput={on_input.clone()}
                    />
                </div>
                if busy.get() {
                    <button
                        id="chat_stop_button"
                        onclick={
                            let agent = agent.clone();
                            move |_: MouseEvent| agent.stop()
                        }
                    />
                } else {
                    <button
                        id="chat_send_button"
                        onclick={
                            let submit = submit.clone();
                            move |_: MouseEvent| submit()
                        }
                    />
                }
            </div>
        }
    };

    scope.effect(move || {
        let text = text.value();
        let mirror = mirror.clone();
        after_commit(move || {
            let content = perspective_js::utils::global::document().create_text_node(&text);
            set_mirror(&mirror, &content);
        });
    });

    view
}
