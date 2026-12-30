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
use perspective_ui::{Scope, View, after_commit, component, html, untracked};
use web_sys::*;

use super::{ColumnSelectorMsg, Selector, held, shown_config};
use crate::components::columns::column_views::{ExprEditButton, TypeIcon, icon_name};
use crate::components::settings_panel::Engines;
use crate::config::ColumnSelectMode;
use crate::renderer::*;
use crate::session::aggregate_hints_update::*;
use crate::session::*;
use crate::tasks::apply_and_render;
use crate::utils::*;

/// The column a message acts on.
struct InactiveColumnProps {
    /// Column name
    name: String,

    /// The view config as the column selector shows it.
    view_config: PtrEqRc<ViewConfig>,
    session: Session,
    renderer: Renderer,
}

pub enum InactiveColumnMsg {
    ActivateColumn(bool),
    MouseEnter(bool),
    MouseLeave(bool),

    /// A store field or a property the view read has changed.
    StoreChanged,
}

use InactiveColumnMsg::*;

/// Whether the pointer is over the column, and whether the column shows it.
#[derive(Clone, Default, PartialEq, perspective_ui::Store)]
struct Hover {
    mouseover: bool,
    shown: bool,
}

#[component]
pub fn InactiveColumn(id: String, selector: Selector) -> View {
    let scope = Scope::current();
    let found = held(&scope, {
        let lists = selector.lists.clone();
        let id = id.clone();
        move || lists.get().inactive.iter().find(|x| x.name == id).cloned()
    });

    let Some(row) = found else {
        return View::default();
    };

    let (hover, link) = scope.reducer(Hover::default(), {
        let selector = selector.clone();
        let name = id.clone();
        move |hover: &Hover, msg, _| match msg {
            StoreChanged => Hover {
                mouseover: hover.mouseover,
                shown: hover.mouseover,
            },
            ActivateColumn(shift_key) => {
                let Engines { session, renderer } = untracked(|| selector.engines.get());
                let props = InactiveColumnProps {
                    name: name.clone(),
                    view_config: untracked(|| shown_config(&session)),
                    session,
                    renderer,
                };

                props.activate_column(props.name.to_owned(), shift_key);
                selector.link.send(ColumnSelectorMsg::Redraw);
                hover.clone()
            },
            MouseEnter(is_render) => Hover {
                mouseover: is_render,
                shown: if is_render { is_render } else { hover.shown },
            },
            MouseLeave(is_render) => Hover {
                mouseover: false,
                shown: if is_render { false } else { hover.shown },
            },
        }
    });

    scope.effect({
        let selector = selector.clone();
        let row = row.clone();
        let link = link.clone();
        move || {
            row.get();
            selector.engines.get().session.store().metadata();
            let link = link.clone();
            after_commit(move || link.send(StoreChanged));
        }
    });

    let add_column = {
        let link = link.clone();
        move |event: MouseEvent| {
            if event.button() == 0 {
                link.send(ActivateColumn(event.shift_key()));
            }
        }
    };

    let ondragend = {
        let presentation = selector.presentation.clone();
        move |_: DragEvent| presentation.notify_drag_end()
    };

    let ondragstart = {
        let event_name = id.clone();
        let presentation = selector.presentation.clone();
        let link = link.clone();
        move |event: DragEvent| {
            if presentation.set_drag_image(&event) {
                presentation.notify_drag_start(event_name.to_string(), DragEffect::Copy(None));
            }

            link.send(MouseLeave(true));
        }
    };

    let onmouseout = {
        let link = link.clone();
        move |_: MouseEvent| link.send(MouseLeave(true))
    };

    let onmouseover = move |event: MouseEvent| link.send(MouseEnter(event.which() == 0));
    let is_active_class = {
        let lists = selector.lists.clone();
        move || format!("{} shift-alt-icon", lists.get().select_mode)
    };

    let class = {
        let row = row.clone();
        move || {
            let mut class = "column-selector-column".to_owned();
            if !row.get().visible {
                class.push_str(" column-selector-column-hidden");
            }

            if hover.shown() {
                class.push_str(" dragdrop-hover");
            }

            class
        }
    };

    let index = row.clone();
    let col_type = row.clone();
    let is_disabled = row.clone();
    let is_editing = row.clone();
    let has_info = row;
    html! {
        <div
            data-index={index.get().idx.to_string()}
            onmouseover={onmouseover}
            onmouseout={onmouseout}
            class={class()}
        >
            <span onmousedown={add_column} class={is_active_class()} />
            <div
                draggable="true"
                ondragstart={ondragstart}
                ondragend={ondragend}
                class="column-selector-draggable column-selector-column-title"
            >
                <div class="column-selector-column-border">
                    <span class="drag-handle icon" />
                    <TypeIcon ty={move || icon_name(col_type.get().col_type)} />
                    <span class="column_name">{ id.clone() }</span>
                    <span class="column-selector--spacer" />
                    <ExprEditButton
                        name={id.clone()}
                        on_open={selector.on_open_expr_panel.clone()}
                        is_disabled={move || {
                            let row = is_disabled.get();
                            !(row.is_expression || row.is_window || row.has_info)
                        }}
                        is_editing={move || is_editing.get().is_editing}
                        has_info={move || has_info.get().has_info}
                    />
                </div>
            </div>
        </div>
    }
}

impl InactiveColumnProps {
    /// Add a column to the active columns, which corresponds to the `columns`
    /// field of the `JsPerspectiveViewConfig`.
    ///
    /// # Arguments
    /// - `name` The name of the column to de-activate, which is a unique ID
    ///   with respect to `columns`.
    /// - `shift` whether to toggle or select this column.
    pub fn activate_column(&self, name: String, shift: bool) {
        let mut columns = self.view_config.columns.clone();
        let max_cols = self.renderer.metadata().config_column_names.len();

        if let Some(last_filled) = columns.iter().rposition(|x| !x.is_none()) {
            columns.truncate(last_filled + 1);

            let mode = self.renderer.metadata().select_mode;
            if (mode == ColumnSelectMode::Select) ^ shift {
                columns.clear();
            } else {
                columns.retain(|x| x.as_ref() != Some(&name));
            }

            columns.push(Some(name));
        }

        self.apply_columns(
            columns
                .into_iter()
                .pad_using(max_cols, |_| None)
                .collect::<Vec<_>>(),
        );
    }

    fn apply_columns(&self, columns: Vec<Option<String>>) {
        let mut config = ViewConfigUpdate {
            columns: Some(columns),
            ..ViewConfigUpdate::default()
        };

        let plugin = self.renderer.metadata();
        config.set_update_aggregate_hints(
            &self.session.store().metadata(),
            &self.view_config,
            Some(&plugin),
            &plugin,
        );

        if let Ok(task) = apply_and_render(&self.session, &self.renderer, config) {
            spawn_owned("inactive-column", task);
        }
    }
}
