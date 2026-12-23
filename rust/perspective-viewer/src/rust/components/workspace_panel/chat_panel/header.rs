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

use yew::prelude::*;

use crate::agent::{AgentSlot, EntitlementState};

#[derive(Properties, PartialEq)]
pub struct ChatHeaderProps {
    pub agent: AgentSlot,
    pub entitlements: Vec<EntitlementState>,
    pub busy: bool,
    pub empty: bool,
}

#[function_component]
pub fn ChatHeader(props: &ChatHeaderProps) -> Html {
    let chips = props
        .entitlements
        .iter()
        .map(|state| {
            let enabled = state.enabled;
            let entitlement = AttrValue::from(state.entitlement.clone());
            let onclick = {
                let agent = props.agent.clone();
                let entitlement = entitlement.clone();
                Callback::from(move |_: MouseEvent| agent.set_entitlement(&entitlement, !enabled))
            };

            html! {
                <button
                    class="chat-entitlement"
                    style={label_style(&entitlement)}
                    data-entitlement={entitlement}
                    aria-pressed={enabled.to_string()}
                    title={state.tools.join(", ")}
                    disabled={props.busy}
                    {onclick}
                />
            }
        })
        .collect::<Html>();

    let onreset = {
        let agent = props.agent.clone();
        Callback::from(move |_: MouseEvent| {
            let agent = agent.clone();
            wasm_bindgen_futures::spawn_local(async move { agent.reset().await });
        })
    };

    html! {
        <div id="chat_header" class="sidebar-controls">
            { chips }
            <button id="chat_reset_button" disabled={props.busy || props.empty} onclick={onreset} />
        </div>
    }
}

/// The theme's label for an entitlement, or its own name where there is none.
fn label_style(entitlement: &str) -> String {
    let name = entitlement.replace('_', "-");
    format!(
        "--chat-entitlement--content:var(--psp-label--chat-entitlement--{name}--content,\
         attr(data-entitlement))"
    )
}
