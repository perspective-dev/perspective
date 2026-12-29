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

use perspective_js::utils::ApiFuture;
use perspective_ui::{Dyn, Scope, State, Value, View, after_commit, component, html, untracked};
use web_sys::MouseEvent;

use crate::components::settings_panel::Engines;
use crate::presentation::Presentation;
use crate::session::SessionPropsStore;
use crate::tasks::release_derived;
use crate::utils::{AddListener, read_intl_string};
use crate::workspace::Workspace;

pub enum DerivedControlMsg {
    /// A store field the view read has changed.
    StoreChanged,

    Release(bool),

    /// Some panel's table binding changed, which the consumer count
    /// ([`Workspace::derived_consumers`]) follows.
    Refresh,
}

/// The derived tables a panel's table descends from, ending in its own.
#[derive(Clone, PartialEq)]
struct Stack {
    chain: Vec<String>,
    is_snapshot: bool,
    sole_consumer: bool,
}

fn read(engines: &Engines, workspace: &Workspace) -> Option<Stack> {
    let store = engines.session.store();
    store.config();
    let metadata = store.metadata();
    let bound = engines
        .session
        .get_table()
        .map(|x| x.get_name().to_owned())
        .unwrap_or_default();

    if !workspace.is_derived(&bound) {
        return None;
    }

    let is_snapshot = !metadata.get_features().is_some_and(|x| x.on_update);
    let mut chain = workspace.derived_ancestors(&bound);
    chain.reverse();
    chain.push(bound.clone());
    chain.remove(0);
    Some(Stack {
        chain,
        is_snapshot,
        sole_consumer: workspace.derived_consumers(&bound) == 1,
    })
}

/// The chain of derived tables above the columns, with a button to go back to
/// the parent table.
#[component]
pub fn DerivedControl(
    engines: Dyn<Engines>,
    presentation: Presentation,
    workspace: Workspace,
) -> View {
    let scope = Scope::current();
    let start = untracked(|| read(&engines.get(), &workspace));
    let (stack, link) = scope.reducer(Value(start), {
        let engines = engines.clone();
        let presentation = presentation.clone();
        let workspace = workspace.clone();
        move |stack: &Value<Option<Stack>>, msg, _| match msg {
            DerivedControlMsg::StoreChanged | DerivedControlMsg::Refresh => {
                Value(untracked(|| read(&engines.get(), &workspace)))
            },
            DerivedControlMsg::Release(delete) => {
                let Engines { session, renderer } = untracked(|| engines.get());
                let presentation = presentation.clone();
                let workspace = workspace.clone();
                let effect = workspace.effects().guard();
                ApiFuture::spawn(async move {
                    let _effect = effect;
                    release_derived(&session, &renderer, &presentation, &workspace, delete).await
                });

                stack.clone()
            },
        }
    });

    let bindings_sub = workspace.bindings_changed().add_listener({
        let link = link.clone();
        move |_| link.send(DerivedControlMsg::Refresh)
    });

    scope.on_cleanup(move || drop(bindings_sub));
    scope.effect({
        let link = link.clone();
        move || {
            let store = engines.get().session.store().clone();
            store.has_table();
            store.config();
            store.metadata();
            let link = link.clone();
            after_commit(move || link.send(DerivedControlMsg::StoreChanged));
        }
    });

    let release = move |event: MouseEvent| {
        if event.button() == 0 {
            link.send(DerivedControlMsg::Release(event.shift_key()));
        }
    };

    let levels = {
        let stack = stack.clone();
        move || {
            let chain = stack.value().map(|x| x.chain).unwrap_or_default();
            let last = chain.len().saturating_sub(1);
            chain
                .into_iter()
                .enumerate()
                .map(|(idx, name)| (idx == last, name))
                .collect::<Vec<_>>()
        }
    };

    let shown = stack.clone();
    html! {
        if shown.value().is_some() {
            <div id="derived_stack">
                for (is_own, name) in levels() {
                    {..level_view(is_own, name, &stack, &presentation, release.clone())}
                }
            </div>
        }
    }
}

fn level_view(
    is_own: bool,
    name: String,
    stack: &State<Option<Stack>>,
    presentation: &Presentation,
    release: impl Fn(MouseEvent) + Clone + 'static,
) -> View {
    let intl = {
        let presentation = presentation.clone();
        move |slug: &str, fallback: &str| {
            read_intl_string(presentation.viewer_elem(), slug)
                .unwrap_or_else(|| fallback.to_owned())
        }
    };

    let is_snapshot = {
        let stack = stack.clone();
        move || stack.value().is_some_and(|x| x.is_snapshot)
    };

    let sole_consumer = {
        let stack = stack.clone();
        Dyn::new(move || stack.value().is_some_and(|x| x.sole_consumer))
    };

    let snapshot_title = {
        let intl = intl.clone();
        move || {
            intl(
                "derived-snapshot-title",
                "This data source does not stream - this table's data is fixed at the point it \
                 was derived.",
            )
        }
    };

    let release_title = {
        let sole_consumer = sole_consumer.clone();
        move || {
            if sole_consumer.get() {
                intl(
                    "derived-release-delete-title",
                    "Back to the parent table - shift-click to delete this one",
                )
            } else {
                intl("derived-release-title", "Back to the parent table")
            }
        }
    };

    let close_class = move || {
        if sole_consumer.get() {
            "derived_release shift-alt-icon"
        } else {
            "derived_release"
        }
    };

    let level_class = if is_own {
        "derived_level is-own"
    } else {
        "derived_level"
    };

    html! {
        <div class={level_class}>
            <div class="derived_label_wrapper">
                <span class="derived_icon" />
                <span class="derived_label">{ name.clone() }</span>
            </div>
            if is_snapshot() {
                <span title={snapshot_title()} class={"derived_snapshot"} />
            }
            if is_own {
                <span title={release_title()} onmousedown={release.clone()} class={close_class()} />
            } else {
                <span class="derived_release disabled" />
            }
        </div>
    }
}
