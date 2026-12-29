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

use std::rc::Rc;

use perspective_client::config::Filter;
use perspective_ui::{Dyn, View, component, html};
use web_sys::MouseEvent;

/// The global-filter bar: the element-level filters (fed by master/detail
/// selection) as removable chips, rendered inline in the `StatusBar` between
/// the row stats and the menu icons. Purely presentational — the parent owns
/// the filter set and applies it.
#[component]
pub fn GlobalFilterBar(filters: Dyn<Vec<Filter>>, on_remove: Rc<dyn Fn(usize)>) -> View {
    let chips = move || {
        filters
            .get()
            .iter()
            .enumerate()
            .map(|(index, filter)| {
                let label = format!("{} {} {}", filter.column(), filter.op(), filter.term());
                (index, label)
            })
            .collect::<Vec<_>>()
    };

    let chip = move |index: usize, label: String| {
        let on_remove = on_remove.clone();
        let onclick = move |e: MouseEvent| {
            e.stop_propagation();
            on_remove(index);
        };

        html! {
            <span class="global-filter-chip">
                <span class="global-filter-chip-label">{ label.clone() }</span>
                <span onclick={onclick} class="global-filter-chip-remove">"×"</span>
            </span>
        }
    };

    html! {
        <div id="global_filter_bar">
            <span class="global-filter-bar-chips">
                for (index, label) in chips() {
                    {..chip(index, label)}
                }
            </span>
        </div>
    }
}
