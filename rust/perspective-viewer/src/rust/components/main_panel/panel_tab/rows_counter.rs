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

use perspective_ui::{Dyn, View, component, html};

use crate::session::ViewStats;
use crate::utils::u32Ext;

/// The spans of a counter: each one's class and text.
fn parts(stats: &Option<ViewStats>) -> Option<Vec<(Option<&'static str>, String)>> {
    let total = |x: String| (Some("total"), format!(" ({x})"));
    let by = || (Some("x"), " / ".to_owned());
    let plain = |x: String| (None, x);
    match *stats.as_ref()? {
        ViewStats {
            num_table_cells: Some((tr, tc)),
            num_view_cells: Some((vr, vc)),
            is_group_by: true,
            ..
        }
        | ViewStats {
            num_table_cells: Some((tr, tc)),
            num_view_cells: Some((vr, vc)),
            is_filtered: true,
            ..
        } if vc != tc => Some(vec![
            plain(vr.to_formatted_string()),
            total(tr.to_formatted_string()),
            by(),
            plain(vc.to_formatted_string()),
            total(tc.to_formatted_string()),
        ]),
        ViewStats {
            num_table_cells: Some((tr, _)),
            num_view_cells: Some((vr, vc)),
            is_group_by: true,
            ..
        }
        | ViewStats {
            num_table_cells: Some((tr, _)),
            num_view_cells: Some((vr, vc)),
            is_filtered: true,
            ..
        } => Some(vec![
            plain(vr.to_formatted_string()),
            total(tr.to_formatted_string()),
            by(),
            plain(vc.to_formatted_string()),
        ]),
        ViewStats {
            num_table_cells: Some((_, tc)),
            num_view_cells: Some((vr, vc)),
            ..
        } if vc != tc => Some(vec![
            plain(vr.to_formatted_string()),
            by(),
            plain(vc.to_formatted_string()),
            total(tc.to_formatted_string()),
        ]),
        ViewStats {
            num_table_cells: Some((tr, tc)),
            ..
        } => Some(vec![
            plain(tr.to_formatted_string()),
            by(),
            plain(tc.to_formatted_string()),
        ]),
        ViewStats {
            num_table_cells: None,
            ..
        } => None,
    }
}

/// Shows a panel's `Table`/`View` dimensions in its `PanelTab` header.
#[component]
pub fn RowsCounter(stats: Dyn<Option<ViewStats>>) -> View {
    let has_rows = {
        let stats = stats.clone();
        move || parts(&stats.get()).is_some()
    };

    let spans = move || {
        parts(&stats.get())
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .map(|(index, (class, text))| (index, class, text))
            .collect::<Vec<_>>()
    };

    html! {
        if has_rows() {
            <span id="rows">
                for (_, class, text) in spans() {
                    <span class={class}>{ text }</span>
                }
            </span>
        } else {
            <span />
        }
    }
}
