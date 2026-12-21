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
use web_sys::*;
use yew::prelude::*;

use crate::components::columns::dragdrop_list::*;
use crate::components::columns::type_icon::TypeIcon;
use crate::presentation::Presentation;
use crate::renderer::*;
use crate::session::*;
use crate::tasks::apply_and_render;
use crate::utils::*;

#[derive(Properties)]
pub struct SortColumnProps {
    pub sort: Sort,
    pub idx: usize,

    // State
    pub session: Session,
    pub renderer: Renderer,
    pub presentation: Presentation,
}

impl PartialEq for SortColumnProps {
    fn eq(&self, other: &Self) -> bool {
        self.sort == other.sort && self.idx == other.idx && self.session == other.session
    }
}

impl DragDropListItemProps for SortColumnProps {
    type Item = Sort;

    fn get_item(&self) -> Sort {
        self.sort.clone()
    }
}

pub enum SortColumnMsg {
    /// A store field the view read has changed.
    StoreChanged,

    SortDirClick(bool),
}

/// A `SortColumn` includes the column name and `SortDir` arrow, a clickable
/// button which cycles through the available `SortDir` states.
pub struct SortColumn {
    /// Re-renders this component when a store field its view read changes.
    tracker: Tracker,
}

impl Component for SortColumn {
    type Message = SortColumnMsg;
    type Properties = SortColumnProps;

    fn create(ctx: &Context<Self>) -> Self {
        Self {
            tracker: Tracker::new(ctx.link().callback(|()| SortColumnMsg::StoreChanged)),
        }
    }

    fn update(&mut self, ctx: &Context<Self>, msg: SortColumnMsg) -> bool {
        match msg {
            SortColumnMsg::StoreChanged => true,
            SortColumnMsg::SortDirClick(shift_key) => {
                let view_config = ctx.props().session.store().peek().config.clone();
                let is_split = view_config.split_by.is_empty();
                let mut sort = view_config.sort.clone();
                let sort_column = &mut sort.get_mut(ctx.props().idx).expect("Sort on no column");
                sort_column.1 = sort_column.1.cycle(!is_split, shift_key);
                let update = ViewConfigUpdate {
                    sort: Some(sort),
                    ..ViewConfigUpdate::default()
                };

                let session = ctx.props().session.clone();
                let renderer = ctx.props().renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, update) {
                    spawn_owned("sort-column", task);
                }

                false
            },
        }
    }

    fn view(&self, ctx: &Context<Self>) -> Html {
        let onclick = left_click(
            ctx.link()
                .callback(|event: MouseEvent| SortColumnMsg::SortDirClick(event.shift_key())),
        );

        let dragstart = Callback::from({
            let event_name = ctx.props().sort.0.to_owned();
            let presentation = ctx.props().presentation.clone();
            move |event: DragEvent| {
                if presentation.set_drag_image(&event) {
                    presentation.notify_drag_start(
                        event_name.to_string(),
                        DragEffect::from_drag(&event, DragTarget::Sort),
                    )
                }
            }
        });

        let dragend = Callback::from({
            let presentation = ctx.props().presentation.clone();
            move |_event| presentation.notify_drag_end()
        });

        let metadata = self.tracker.track(|| {
            let store = ctx.props().session.store();
            store.config();
            store.metadata()
        });

        let col_type = metadata
            .get_column_table_type(&ctx.props().sort.0.to_owned())
            .unwrap_or(ColumnType::Integer);

        html! {
            <div
                class="pivot-column-draggable"
                draggable="true"
                ondragstart={dragstart}
                ondragend={dragend}
            >
                <div class="pivot-column-border">
                    <span class="drag-handle icon" />
                    <TypeIcon ty={col_type} />
                    // <TypeIcon ty={ColumnType::String} />
                    <span class="column_name">{ ctx.props().sort.0.to_owned() }</span>
                    <span
                        class={format!("sort-icon {}", ctx.props().sort.1)}
                        onmousedown={onclick}
                    />
                </div>
            </div>
        }
    }
}
