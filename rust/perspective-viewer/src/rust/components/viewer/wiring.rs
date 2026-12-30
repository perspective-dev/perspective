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

//! Engine → root wiring: the PubSub subscriptions and direct callbacks
//! through which the workspace and the engines tell the root of a change
//! that is not in a store.

use super::Context;
use crate::utils::*;

/// Element-level (shared, not per-panel) subscriptions: presentation +
/// drag/drop. Created once at construction.
pub(super) fn create_shared_subscriptions(ctx: &Context) -> Vec<Subscription> {
    let presentation_props_sub = {
        let presentation = ctx.props().presentation.clone();
        let cb_theme = ctx
            .link()
            .callback(|link, _: (PtrEqRc<Vec<String>>, Option<usize>)| link.redraw());

        let cb_column_settings = {
            let pres = presentation.clone();
            ctx.link().callback(move |link, _: (bool, Option<String>)| {
                link.update_column_settings(pres.get_open_column_settings())
            })
        };

        let sub1 = presentation.theme_config_updated.add_listener(cb_theme);
        let sub2 = presentation
            .column_settings_open_changed
            .add_listener(cb_column_settings);

        vec![sub1, sub2]
    };

    let staged_sub = {
        let cb = ctx.link().callback(|link, ()| link.layout_changed());
        ctx.props()
            .workspace
            .staged_changed()
            .add_notify_listener(&cb)
    };

    let mut subscriptions = Vec::new();
    subscriptions.extend(presentation_props_sub);
    subscriptions.push(staged_sub);
    subscriptions
}
