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

mod aggregate_selector;

use std::collections::HashSet;
use std::rc::Rc;

use perspective_client::config::*;
use perspective_ui::{Dyn, Memo, Scope, View, after_commit, component, html, untracked};
use web_sys::*;

use self::aggregate_selector::*;
use super::{ActiveRow, ColumnSelectorMsg, Selector, Slot, held, shown_config};
use crate::components::columns::column_dropdown::InPlaceColumn;
use crate::components::columns::column_views::{
    ColumnRow, EmptyColumn, ExprEditButton, InvalidColumn, icon_name, primary,
};
use crate::components::columns::type_icon::TypeIconType;
use crate::components::settings_panel::Engines;
use crate::config::ColumnSelectMode;
use crate::renderer::*;
use crate::session::aggregate_hints_update::*;
use crate::session::duplicate_column_update::*;
use crate::session::*;
use crate::tasks::apply_and_render;
use crate::utils::*;

/// The column a message acts on.
struct ActiveColumnProps {
    /// The column's index in the list.
    idx: usize,

    /// The view config as the column selector shows it.
    view_config: PtrEqRc<ViewConfig>,
    session: Session,
    renderer: Renderer,
}

pub enum ActiveColumnMsg {
    DeactivateColumn(String, bool),
    MouseEnter(bool),
    MouseLeave(bool),
    New(InPlaceColumn),

    /// A store field or a property the view read has changed.
    StoreChanged,
}

use ActiveColumnMsg::*;

/// Whether the pointer is over the column, and whether the column shows it.
#[derive(Clone, Default, PartialEq, perspective_ui::Store)]
struct Hover {
    mouseover: bool,
    shown: bool,
}

impl Hover {
    fn rendered(&self) -> Self {
        Self {
            mouseover: self.mouseover,
            shown: self.mouseover,
        }
    }
}

fn update(props: &ActiveColumnProps, hover: &Hover, msg: ActiveColumnMsg) -> Hover {
    match msg {
        StoreChanged => hover.rendered(),
        DeactivateColumn(column, shift_key) => {
            props.deactivate_column(column, shift_key);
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
        New(InPlaceColumn::Column(col)) => {
            let mut view_config = (*props.view_config).clone();
            let is_duplicate = view_config.columns.contains(&Some(col.clone()));
            let update = if is_duplicate {
                view_config.create_duplicate_column_update(
                    &col,
                    props.idx,
                    &props.session.store().metadata(),
                    &props.renderer.metadata(),
                )
            } else {
                if props.idx >= view_config.columns.len() {
                    view_config.columns.push(Some(col));
                } else {
                    view_config.columns[props.idx] = Some(col);
                }

                let mut update = ViewConfigUpdate {
                    columns: Some(view_config.columns),
                    ..ViewConfigUpdate::default()
                };

                props.hint_aggregates(&mut update);
                update
            };

            if let Ok(task) = apply_and_render(&props.session, &props.renderer, update) {
                spawn_owned("active-column", task);
            }

            hover.rendered()
        },
        New(InPlaceColumn::Expression(col)) => {
            let mut view_config = (*props.view_config).clone();
            if props.idx >= view_config.columns.len() {
                view_config.columns.push(Some(col.name.as_ref().to_owned()));
            } else {
                view_config.columns[props.idx] = Some(col.name.as_ref().to_owned());
            }

            view_config.expressions.insert(&col);
            let mut update = ViewConfigUpdate {
                columns: Some(view_config.columns),
                expressions: Some(view_config.expressions),
                ..ViewConfigUpdate::default()
            };

            props.hint_aggregates(&mut update);
            if let Ok(task) = apply_and_render(&props.session, &props.renderer, update) {
                spawn_owned("active-column", task);
            }

            hover.rendered()
        },
    }
}

/// An [`ActiveColumn`] indicates a column which is part of the `columns` field
/// of a [`ViewConfig`].  It shows additional column details in context (like
/// selected aggregate), and supports drag/drop and missing entries.
#[component]
pub fn ActiveColumn(id: String, selector: Selector) -> View {
    let scope = Scope::current();
    let found = held(&scope, {
        let lists = selector.lists.clone();
        move || lists.get().active.iter().find(|x| x.key == id).cloned()
    });

    let Some(row) = found else {
        return View::default();
    };

    let (hover, link) = scope.reducer(Hover::default(), {
        let selector = selector.clone();
        let row = row.clone();
        move |hover: &Hover, msg, _| {
            let Engines { session, renderer } = untracked(|| selector.engines.get());
            let is_select = matches!(msg, DeactivateColumn(..));
            let props = ActiveColumnProps {
                idx: untracked(|| row.get().idx),
                view_config: untracked(|| shown_config(&session)),
                session,
                renderer,
            };

            let next = update(&props, hover, msg);
            if is_select {
                selector.link.send(ColumnSelectorMsg::Redraw);
            }

            next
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

    let style = {
        let row = row.clone();
        move || {
            let path: String = row
                .get()
                .label
                .unwrap_or_default()
                .chars()
                .map(|x| {
                    if x.is_alphanumeric() {
                        x.to_ascii_lowercase()
                    } else {
                        '-'
                    }
                })
                .collect();

            format!("--default-column-title:var(--psp-label--column-{path}--content)")
        }
    };

    let outer_class = {
        let row = row.clone();
        move || {
            let row = row.get();
            let mut class = "column-selector-column".to_owned();
            if hover.shown() {
                class.push_str(" dragdrop-hover");
            }

            if row.is_modified {
                class.push_str(" is-modified");
            }

            if row.is_dragover {
                class.push_str(" dragover-container");
            }

            class
        }
    };

    let is_named = {
        let row = row.clone();
        move || matches!(untracked(|| row.get().slot), Slot::Named(_))
    };

    let onmouseover = {
        let link = link.clone();
        let is_named = is_named.clone();
        move |event: MouseEvent| {
            if is_named() {
                link.send(MouseEnter(event.which() == 0));
            }
        }
    };

    let onmouseout = {
        let link = link.clone();
        move |_: MouseEvent| {
            if is_named() {
                link.send(MouseLeave(true));
            }
        }
    };

    let ondragenter = {
        let selector = selector.clone();
        let row = row.clone();
        move |event: DragEvent| {
            if event.related_target().is_some() {
                event.stop_propagation();
                event.prevent_default();
            }

            let idx = untracked(|| row.get().idx);
            selector
                .link
                .send(ColumnSelectorMsg::HoverActiveIndex(Some(idx)));
        }
    };

    let has_clear = {
        let row = row.clone();
        move || {
            let row = row.get();
            row.has_clear && row.label.is_some()
        }
    };

    let clear = selector.link.clone();

    let slot = {
        let row = row.clone();
        let lists = selector.lists.clone();
        move || {
            let slot = row.get().slot;
            let is_aggregated = matches!(slot, Slot::Named(_)) && lists.get().is_aggregated;
            Some((slot, is_aggregated))
        }
    };

    let column = Column {
        selector,
        row: row.clone(),
        link,
    };

    let label = row.clone();
    let index = row;
    html! {
        <div
            data-label={label.get().label}
            style={style()}
            data-index={index.get().idx.to_string()}
            onmouseover={onmouseover}
            onmouseout={onmouseout}
            ondragenter={ondragenter}
            class={outer_class()}
        >
            if has_clear() {
                <span
                    id="clear-columns"
                    onmousedown={
                        let clear = clear.clone();
                        primary(move || clear.send(ColumnSelectorMsg::ClearColumns))
                    }
                />
            }
            for (slot, is_aggregated) in slot() {
                {..column.slot_view(slot, is_aggregated)}
            }
        </div>
    }
}

#[derive(Clone)]
struct Column {
    selector: Selector,
    row: Memo<ActiveRow>,
    link: perspective_ui::Dispatch<ActiveColumnMsg>,
}

impl Column {
    fn slot_view(&self, slot: Slot, is_aggregated: bool) -> View {
        match slot {
            Slot::Empty => {
                let on_select: Rc<dyn Fn(InPlaceColumn)> = Rc::new({
                    let link = self.link.clone();
                    move |column| link.send(New(column))
                });

                html! {
                    <EmptyColumn
                        column_dropdown={self.selector.column_dropdown.clone()}
                        exclude={HashSet::new}
                        on_select={on_select.clone()}
                    />
                }
            },
            Slot::Invalid => html! { <InvalidColumn /> },
            Slot::Named(name) => self.named_view(name, is_aggregated),
        }
    }

    fn named_view(&self, name: String, is_aggregated: bool) -> View {
        let Self {
            selector,
            row,
            link,
        } = self.clone();

        let is_dragover = untracked(|| row.get().is_dragover);
        let remove_column = {
            let link = link.clone();
            let row = row.clone();
            let event_name = name.clone();
            move |event: MouseEvent| {
                if event.button() == 0 && !untracked(|| row.get().is_required) {
                    link.send(DeactivateColumn(event_name.to_owned(), event.shift_key()));
                }
            }
        };

        let ondragstart: Rc<dyn Fn(DragEvent)> = Rc::new({
            let event_name = name.clone();
            let presentation = selector.presentation.clone();
            move |event: DragEvent| {
                if presentation.set_drag_image(&event) {
                    presentation.notify_drag_start(
                        event_name.to_string(),
                        DragEffect::from_drag(&event, DragTarget::Active),
                    );
                }

                link.send(MouseLeave(false));
            }
        });

        let ondragend: Rc<dyn Fn(DragEvent)> = Rc::new({
            let presentation = selector.presentation.clone();
            move |_: DragEvent| presentation.notify_drag_end()
        });

        let class = {
            let row = row.clone();
            let lists = selector.lists.clone();
            move || {
                let mut class = lists.get().select_mode.clone();
                if row.get().is_required {
                    class.push_str(" required");
                } else {
                    class.push_str(" shift-alt-icon");
                }

                class
            }
        };

        let col_type = {
            let row = row.clone();
            move || {
                icon_name(
                    row.get()
                        .col_type
                        .map_or(TypeIconType::Untyped, TypeIconType::Type),
                )
            }
        };

        let aggregate: Option<Rc<dyn Fn() -> View>> = is_aggregated.then(|| {
            let name = name.clone();
            let engines = selector.engines.clone();
            Rc::new(move || {
                html! { <AggregateSelector column={name.clone()} engines={engines.clone()} /> }
            }) as Rc<dyn Fn() -> View>
        });

        let trailing: Rc<dyn Fn() -> View> = Rc::new({
            let name = name.clone();
            let on_open = selector.on_open_expr_panel.clone();
            move || {
                let is_editing = row.clone();
                let is_disabled = row.clone();
                let has_info = row.clone();
                html! {
                    <ExprEditButton
                        name={name.clone()}
                        on_open={on_open.clone()}
                        is_disabled={move || !is_disabled.get().show_edit_btn}
                        is_editing={move || is_editing.get().is_editing}
                        has_info={move || has_info.get().has_info}
                    />
                }
            }
        });

        let wrapper_class = Dyn::constant(
            if is_dragover {
                "dragover empty-named"
            } else {
                ""
            }
            .to_owned(),
        );

        html! {
            <span onmousedown={remove_column} class={class()} />
            <ColumnRow
                name={name.clone()}
                col_type={col_type}
                wrapper_class={wrapper_class}
                on_drag_start={ondragstart.clone()}
                on_drag_end={ondragend.clone()}
                aggregate?={aggregate.clone()}
                trailing={trailing.clone()}
            />
        }
    }
}

impl ActiveColumnProps {
    /// Remove an active column from `columns`, or alternatively make this
    /// column the only column in `columns` if the shift key is set (via the
    /// `shift` flag).
    ///
    /// # Arguments
    /// - `name` The name of the column to de-activate, which is a unique ID
    ///   with respect to `columns`.
    /// - `shift` whether to toggle or select this column.
    fn deactivate_column(&self, name: String, shift: bool) {
        let mut columns = self.view_config.columns.clone();
        let max_cols = self.renderer.metadata().config_column_names.len();

        match self.renderer.metadata().select_mode {
            ColumnSelectMode::Toggle => {
                let Some(index) = columns.iter().position(|x| x.as_ref() == Some(&name)) else {
                    return;
                };

                if max_cols > 0 && index < max_cols - 1 {
                    columns[index] = None;
                } else if !shift && columns.len() > 1 {
                    columns.retain(|x| x.as_ref() != Some(&name));
                } else if shift {
                    columns.clear();
                    columns.push(Some(name));
                }
            },
            ColumnSelectMode::Select => {
                columns.retain(|x| x.as_ref() != Some(&name));
            },
        }

        self.apply_columns(columns);
    }

    fn hint_aggregates(&self, update: &mut ViewConfigUpdate) {
        let plugin = self.renderer.metadata();
        update.set_update_aggregate_hints(
            &self.session.store().metadata(),
            &self.view_config,
            Some(&plugin),
            &plugin,
        );
    }

    fn apply_columns(&self, columns: Vec<Option<String>>) {
        let mut config = ViewConfigUpdate {
            columns: Some(columns),
            ..ViewConfigUpdate::default()
        };

        self.hint_aggregates(&mut config);
        if let Ok(task) = apply_and_render(&self.session, &self.renderer, config) {
            spawn_owned("active-column", task);
        }
    }
}
