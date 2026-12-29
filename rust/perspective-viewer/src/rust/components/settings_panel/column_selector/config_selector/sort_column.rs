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

use perspective_client::config::*;
use perspective_ui::{Dyn, View, component, html, untracked};
use web_sys::*;

use crate::components::columns::column_views::{TypeIcon, drag_end, drag_start, icon_name};
use crate::components::settings_panel::Engines;
use crate::presentation::Presentation;
use crate::session::*;
use crate::tasks::apply_and_render;
use crate::utils::*;

pub enum SortColumnMsg {
    SortDirClick(bool),
}

fn update(engines: &Engines, idx: usize, msg: SortColumnMsg) {
    match msg {
        SortColumnMsg::SortDirClick(shift_key) => {
            let Engines { session, renderer } = engines;
            let view_config = session.store().peek().config.clone();
            let is_split = view_config.split_by.is_empty();
            let mut sort = view_config.sort.clone();
            let sort_column = &mut sort.get_mut(idx).expect("Sort on no column");
            sort_column.1 = sort_column.1.cycle(!is_split, shift_key);
            let update = ViewConfigUpdate {
                sort: Some(sort),
                ..ViewConfigUpdate::default()
            };

            if let Ok(task) = apply_and_render(session, renderer, update) {
                spawn_owned("sort-column", task);
            }
        },
    }
}

/// A `SortColumn` includes the column name and `SortDir` arrow, a clickable
/// button which cycles through the available `SortDir` states.
#[component]
pub fn SortColumn(
    idx: usize,
    column: String,
    engines: Dyn<Engines>,
    presentation: Presentation,
) -> View {
    let onclick = {
        let engines = engines.clone();
        move |event: MouseEvent| {
            if event.button() == 0 {
                let msg = SortColumnMsg::SortDirClick(event.shift_key());
                update(&untracked(|| engines.get()), idx, msg);
            }
        }
    };

    let col_type = {
        let engines = engines.clone();
        let column = column.clone();
        move || {
            let metadata = engines.get().session.store().metadata();
            icon_name(
                metadata
                    .get_column_table_type(&column)
                    .unwrap_or(ColumnType::Integer),
            )
        }
    };

    let class = move || {
        let config = engines.get().session.store().config();
        let dir = config.sort.get(idx).map(|x| x.1).unwrap_or(SortDir::Asc);
        format!("sort-icon {dir}")
    };

    html! {
        <div
            draggable="true"
            ondragstart={drag_start(&presentation, column.clone(), DragTarget::Sort)}
            ondragend={drag_end(&presentation)}
            class="pivot-column-draggable"
        >
            <div class="pivot-column-border">
                <span class="drag-handle icon" />
                <TypeIcon ty={col_type} />
                <span class="column_name">{ column.clone() }</span>
                <span onmousedown={onclick} class={class()} />
            </div>
        </div>
    }
}
