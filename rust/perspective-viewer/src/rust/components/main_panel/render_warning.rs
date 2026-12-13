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

use crate::renderer::Renderer;
use crate::renderer::limits::RenderLimits;
use crate::session::Session;
use crate::tasks::dismiss_render_warning_callback;
use crate::utils::{Subscription, left_click};

#[derive(Properties, PartialEq)]
pub struct RenderWarningProps {
    pub session: Session,
    pub renderer: Renderer,
}

pub enum RenderWarningMsg {
    LimitsChanged,
}

/// The active panel's render-cap warning, which subscribes to its
/// `Renderer::render_limits_changed` itself.
pub struct RenderWarning {
    limits: Option<RenderLimits>,
    _sub: Subscription,
}

impl RenderWarning {
    fn subscribe(ctx: &Context<Self>) -> Subscription {
        let cb = ctx.link().callback(|()| RenderWarningMsg::LimitsChanged);
        ctx.props()
            .renderer
            .render_limits_changed
            .add_notify_listener(&cb)
    }
}

impl Component for RenderWarning {
    type Message = RenderWarningMsg;
    type Properties = RenderWarningProps;

    fn create(ctx: &Context<Self>) -> Self {
        Self {
            limits: ctx.props().renderer.render_limits(),
            _sub: Self::subscribe(ctx),
        }
    }

    fn changed(&mut self, ctx: &Context<Self>, old: &Self::Properties) -> bool {
        if ctx.props().renderer != old.renderer {
            self._sub = Self::subscribe(ctx);
            self.limits = ctx.props().renderer.render_limits();
        }

        true
    }

    fn update(&mut self, ctx: &Context<Self>, msg: Self::Message) -> bool {
        match msg {
            RenderWarningMsg::LimitsChanged => {
                let limits = ctx.props().renderer.render_limits();
                let changed = limits != self.limits;
                self.limits = limits;
                changed
            },
        }
    }

    fn view(&self, ctx: &Context<Self>) -> Html {
        let (col_warn, row_warn) = match self.limits {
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

        if col_warn.is_none() && row_warn.is_none() {
            return html! {};
        }

        let warning = match (col_warn, row_warn) {
            (Some((x, y)), Some((a, b))) => html! {
                <span style="white-space: nowrap">
                    { "Rendering" }
                    { render_pair(x, y) }
                    { "of columns and" }
                    { render_pair(a, b) }
                    { "of points." }
                </span>
            },
            (Some((x, y)), None) => html! {
                <span style="white-space: nowrap">
                    { "Rendering" }
                    { render_pair(x, y) }
                    { "of columns." }
                </span>
            },
            (None, Some((x, y))) => html! {
                <span style="white-space: nowrap">
                    { "Rendering" }
                    { render_pair(x, y) }
                    { "of points." }
                </span>
            },
            _ => html! { <div /> },
        };

        let on_dismiss =
            dismiss_render_warning_callback(&ctx.props().session, &ctx.props().renderer);

        let onclick = left_click(Callback::from(move |_: MouseEvent| on_dismiss.emit(())));
        html! {
            <>
                <div
                    class="plugin_information plugin_information--warning"
                    id="plugin_information--size"
                >
                    <span class="plugin_information__icon" />
                    <span class="plugin_information__text" id="plugin_information_count">
                        { warning }
                    </span>
                    <span class="plugin_information__actions">
                        <span class="plugin_information__action" onmousedown={onclick}>
                            { "Render all points" }
                        </span>
                    </span>
                </div>
            </>
        }
    }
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

fn render_pair(n: usize, d: usize) -> Html {
    let x = pretty_print_int(n);
    let y = pretty_print_int(d);
    let total = ((n as f64 / d as f64) * 100_f64).floor() as usize;
    html! {
        <span title={format!("${x} / ${y}")} class="plugin_information--overflow-hint">
            { "\u{00a0}" }
            <span class="plugin_information--overflow-hint-percent">{ format!("{}%", total) }</span>
            { "\u{00a0}" }
        </span>
    }
}
