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

use std::cell::RefCell;

use perspective_ui::{Dyn, Scope, Value, View, after_commit, component, html, untracked};
use web_sys::MouseEvent;

use crate::components::settings_panel::Engines;
use crate::renderer::limits::RenderLimits;
use crate::tasks::dismiss_render_warning_callback;
use crate::utils::Callback;

pub enum RenderWarningMsg {
    LimitsChanged,
}

fn pretty_print_int(i: usize) -> String {
    let mut s = String::new();
    let i_str = i.to_string();
    let a = i_str.chars().rev().enumerate();
    for (idx, val) in a {
        if idx != 0 && idx % 3 == 0 {
            s.insert(0, ',');
        }

        s.insert(0, val);
    }

    s
}

fn render_pair(n: usize, d: usize) -> View {
    let x = pretty_print_int(n);
    let y = pretty_print_int(d);
    let total = ((n as f64 / d as f64) * 100_f64).floor() as usize;
    html! {
        <span title={format!("${x} / ${y}")} class={"plugin_information--overflow-hint"}>
            "\u{00a0}"
            <span class="plugin_information--overflow-hint-percent">{ format!("{}%", total) }</span>
            "\u{00a0}"
        </span>
    }
}

type Pair = Option<(usize, usize)>;

/// The capped columns and the capped points, each as shown and in all.
fn warnings(limits: Option<RenderLimits>) -> Option<(Pair, Pair)> {
    let (col_warn, row_warn) = match limits {
        Some(limits) => (
            limits
                .is_col_capped()
                .then(|| (limits.max_cols.unwrap(), limits.num_cols)),
            limits.is_row_capped().then(|| {
                (
                    limits.num_cols * limits.max_rows.unwrap(),
                    limits.num_cols * limits.num_rows,
                )
            }),
        ),
        None => (None, None),
    };

    (col_warn.is_some() || row_warn.is_some()).then_some((col_warn, row_warn))
}

fn warning(col_warn: Pair, row_warn: Pair) -> View {
    match (col_warn, row_warn) {
        (Some((x, y)), Some((a, b))) => html! {
            <span style="white-space: nowrap">
                "Rendering"
                {..render_pair(x, y)}
                "of columns and"
                {..render_pair(a, b)}
                "of points."
            </span>
        },
        (Some((x, y)), None) => html! {
            <span style="white-space: nowrap">
                "Rendering"
                {..render_pair(x, y)}
                "of columns."
            </span>
        },
        (None, Some((x, y))) => html! {
            <span style="white-space: nowrap">
                "Rendering"
                {..render_pair(x, y)}
                "of points."
            </span>
        },
        _ => html! { <div /> },
    }
}

/// The active panel's render-cap warning, which subscribes to its
/// `Renderer::render_limits_changed` itself.
#[component]
pub fn RenderWarning(engines: Dyn<Engines>) -> View {
    let scope = Scope::current();
    let start = untracked(|| engines.get().renderer.render_limits());
    let (limits, link) = scope.reducer(Value(start), {
        let engines = engines.clone();
        move |_: &Value<Option<RenderLimits>>, msg, _| match msg {
            RenderWarningMsg::LimitsChanged => {
                Value(untracked(|| engines.get().renderer.render_limits()))
            },
        }
    });

    let sub = RefCell::new(None);
    scope.effect({
        let engines = engines.clone();
        move || {
            let renderer = engines.get().renderer;
            *sub.borrow_mut() = Some(renderer.render_limits_changed.add_notify_listener(
                &Callback::from({
                    let link = link.clone();
                    move |()| link.send(RenderWarningMsg::LimitsChanged)
                }),
            ));

            let link = link.clone();
            after_commit(move || link.send(RenderWarningMsg::LimitsChanged));
        }
    });

    let onclick = move |event: MouseEvent| {
        if event.button() == 0 {
            let Engines { session, renderer } = untracked(|| engines.get());
            dismiss_render_warning_callback(&session, &renderer).emit(());
        }
    };

    let shown = limits.clone();
    html! {
        if warnings(shown.value()).is_some() {
            <div id="plugin_information--size" class="plugin_information plugin_information--warning">
                <span class="plugin_information__icon" />
                <span id="plugin_information_count" class="plugin_information__text">
                    for (col_warn, row_warn) in warnings(limits.value()) {
                        {..warning(col_warn, row_warn)}
                    }
                </span>
                <span class="plugin_information__actions">
                    <span class="plugin_information__action" onmousedown={onclick.clone()}>
                        "Render all points"
                    </span>
                </span>
            </div>
        }
    }
}
