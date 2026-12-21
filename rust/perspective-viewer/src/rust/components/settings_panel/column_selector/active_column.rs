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

use perspective_client::config::*;
use web_sys::*;
use yew::prelude::*;

use self::aggregate_selector::*;
use crate::components::columns::column_dropdown::{ColumnDropDownElement, InPlaceColumn};
use crate::components::columns::column_selector_column_row::ColumnSelectorColumnRow;
use crate::components::columns::empty_column::EmptyColumn;
use crate::components::columns::expr_edit_button::*;
use crate::components::columns::invalid_column::InvalidColumn;
use crate::config::ColumnSelectMode;
use crate::presentation::{OpenColumnSettings, Presentation};
use crate::queries::*;
use crate::renderer::*;
use crate::session::aggregate_hints_update::*;
use crate::session::duplicate_column_update::*;
use crate::session::*;
use crate::tasks::apply_and_render;
use crate::utils::*;

#[derive(Clone, Properties)]
pub struct ActiveColumnProps {
    /// The column's index in the list.
    pub idx: usize,

    /// The column definition (including name and type).
    pub name: ActiveColumnState,

    /// The column select dropdown menu element.
    pub column_dropdown: ColumnDropDownElement,

    /// `dragenter` event.
    pub ondragenter: Callback<()>,

    /// `dragend` event.
    pub ondragend: Callback<()>,

    /// Fires when this component's select button is clicked.
    pub onselect: Callback<()>,

    /// Fires when this component's expression/config button is clicked.
    pub on_open_expr_panel: Callback<OpenColumnSettings>,

    /// Is this column in a grouped context (does the aggregate selector
    /// need to be visible)?
    #[prop_or_default]
    pub is_aggregated: bool,

    /// Is this column's expression/config side panel open?
    pub is_editing: bool,

    /// Whether this column is an expression column.  Computed by the parent
    /// so that changes to session metadata trigger a re-render via prop diff.
    #[prop_or_default]
    pub is_expression: bool,

    /// Whether this column is a window column.
    #[prop_or_default]
    pub is_window: bool,

    /// Whether this column's `columns_config` entry holds overridden keys.
    #[prop_or_default]
    pub is_modified: bool,

    #[prop_or_default]
    pub is_last_column: bool,

    /// Whether the expression/config edit button should be shown.  Computed
    /// by the parent (`is_expression || can_render_column_styles`).
    #[prop_or_default]
    pub show_edit_btn: bool,

    /// The resolved table column type, if available.  Computed by the parent
    /// from session metadata so that metadata updates trigger re-renders.
    #[prop_or_default]
    pub col_type: Option<ColumnType>,

    /// Fires when this column's "Clear" button, beside its slot label, is
    /// clicked; only the first active column has one.
    #[prop_or_default]
    pub on_clear: Option<Callback<()>>,

    /// State
    /// The view config as the column selector shows it.
    pub view_config: PtrEqRc<ViewConfig>,

    pub session: Session,
    pub presentation: Presentation,
    pub renderer: Renderer,
}

impl PartialEq for ActiveColumnProps {
    fn eq(&self, rhs: &Self) -> bool {
        self.idx == rhs.idx
            && self.name == rhs.name
            && self.is_aggregated == rhs.is_aggregated
            && self.is_editing == rhs.is_editing
            && self.is_expression == rhs.is_expression
            && self.is_window == rhs.is_window
            && self.is_modified == rhs.is_modified
            && self.show_edit_btn == rhs.show_edit_btn
            && self.on_clear.is_some() == rhs.on_clear.is_some()
            && self.col_type == rhs.col_type
            && self.view_config == rhs.view_config
            && self.session == rhs.session
    }
}

pub enum ActiveColumnMsg {
    DeactivateColumn(String, bool),
    MouseEnter(bool),
    MouseLeave(bool),
    New(InPlaceColumn),

    /// A store field the view read has changed.
    StoreChanged,
}

use ActiveColumnMsg::*;

/// An [`ActiveColumn`] indicates a column which is part of the `columns` field
/// of a [`ViewConfig`].  It shows additional column details in context (like
/// selected aggregate), and supports drag/drop and missing entries.
/// TODO Break this into "Active", "Hover" and "Empty"?
pub struct ActiveColumn {
    add_expression_ref: NodeRef,
    mouseover: bool,

    /// Re-renders this component when a store field its view read changes.
    tracker: Tracker,
}

impl Component for ActiveColumn {
    type Message = ActiveColumnMsg;
    type Properties = ActiveColumnProps;

    fn create(ctx: &Context<Self>) -> Self {
        Self {
            add_expression_ref: NodeRef::default(),
            mouseover: false,
            tracker: Tracker::new(ctx.link().callback(|()| StoreChanged)),
        }
    }

    fn update(&mut self, ctx: &Context<Self>, msg: ActiveColumnMsg) -> bool {
        match msg {
            StoreChanged => true,
            DeactivateColumn(column, shift_key) => {
                ctx.props().deactivate_column(column, shift_key);
                ctx.props().onselect.emit(());
                false
            },
            MouseEnter(is_render) => {
                self.mouseover = is_render;
                is_render
            },
            MouseLeave(is_render) => {
                self.mouseover = false;
                is_render
            },
            New(InPlaceColumn::Column(col)) => {
                let mut view_config = (*ctx.props().view_config).clone();
                let is_duplicate = view_config.columns.contains(&Some(col.clone()));
                let update = if is_duplicate {
                    view_config.create_duplicate_column_update(
                        &col,
                        ctx.props().idx,
                        &ctx.props().session.store().metadata(),
                        &ctx.props().renderer.metadata(),
                    )
                } else {
                    if ctx.props().idx >= view_config.columns.len() {
                        view_config.columns.push(Some(col));
                    } else {
                        view_config.columns[ctx.props().idx] = Some(col);
                    }

                    let mut update = ViewConfigUpdate {
                        columns: Some(view_config.columns),
                        ..ViewConfigUpdate::default()
                    };

                    ctx.props().hint_aggregates(&mut update);
                    update
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, update) {
                        spawn_owned("active-column", task);
                    }
                }

                true
            },
            New(InPlaceColumn::Expression(col)) => {
                let mut view_config = (*ctx.props().view_config).clone();
                if ctx.props().idx >= view_config.columns.len() {
                    view_config.columns.push(Some(col.name.as_ref().to_owned()));
                } else {
                    view_config.columns[ctx.props().idx] = Some(col.name.as_ref().to_owned());
                }

                view_config.expressions.insert(&col);
                let mut update = ViewConfigUpdate {
                    columns: Some(view_config.columns),
                    expressions: Some(view_config.expressions),
                    ..ViewConfigUpdate::default()
                };

                ctx.props().hint_aggregates(&mut update);
                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, update) {
                        spawn_owned("active-column", task);
                    }
                }

                true
            },
        }
    }

    fn view(&self, ctx: &Context<Self>) -> Html {
        enum ColumnState {
            Empty,
            Invalid,
            Named(String),
        }

        let metadata = self
            .tracker
            .track(|| ctx.props().session.store().metadata());

        let mut classes = classes![];

        let mut outer_classes = classes!["column-selector-column"];
        if self.mouseover {
            outer_classes.push("dragdrop-hover");
        }

        if ctx.props().is_modified {
            outer_classes.push("is-modified");
        }

        let name = match &ctx.props().name {
            ActiveColumnState {
                label,
                state: ActiveColumnStateData::DragOver,
            } => {
                classes.push("dragover");
                outer_classes.push("dragover-container");
                classes.push("empty-named");

                (
                    label.clone(),
                    ctx.props()
                        .presentation
                        .get_drag_column()
                        .map_or(ColumnState::Empty, ColumnState::Named),
                )
            },
            ActiveColumnState {
                label,
                state: ActiveColumnStateData::Column(name),
            } => (label.clone(), ColumnState::Named(name.to_owned())),
            ActiveColumnState {
                label,
                state: ActiveColumnStateData::Required,
            } => (label.clone(), ColumnState::Empty),
            ActiveColumnState {
                label,
                state: ActiveColumnStateData::Invalid,
            } => (label.clone(), ColumnState::Invalid),
        };

        let clear = ctx
            .props()
            .on_clear
            .as_ref()
            .filter(|_| name.0.is_some())
            .map(|on_clear| {
                let onmousedown = left_click(on_clear.reform(|_| ()));
                html! { <span id="clear-columns" {onmousedown} /> }
            });

        let ondragenter = ctx.props().ondragenter.reform(move |event: DragEvent| {
            // Safari does not set `relatedTarget` so this event must be allowed
            // to bubble so we can count entry/exit stacks to
            // determine true `"dragleave"`.
            if event.related_target().is_some() {
                event.stop_propagation();
                event.prevent_default();
            }
        });

        let path: String = name
            .0
            .clone()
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

        let col_type = ctx.props().col_type;
        match name {
            (label, ColumnState::Empty) => {
                classes.push("empty-named");
                let column_dropdown = ctx.props().column_dropdown.clone();
                let on_select = ctx.link().callback(ActiveColumnMsg::New);
                let exclude = HashSet::new();
                html! {
                    <div
                        class={outer_classes}
                        data-label={label}
                        style={format!("--default-column-title:var(--psp-label--column-{path}--content)")}
                        data-index={ctx.props().idx.to_string()}
                        ondragenter={ondragenter.clone()}
                    >
                        { clear }
                        <EmptyColumn {column_dropdown} {exclude} {on_select} />
                    </div>
                }
            },
            (label, ColumnState::Invalid) => {
                classes.push("empty-named");
                html! {
                    <div
                        class={outer_classes}
                        data-label={label}
                        style={format!("--default-column-title:var(--psp-label--column-{path}--content)")}
                        data-index={ctx.props().idx.to_string()}
                        ondragenter={ondragenter.clone()}
                    >
                        { clear }
                        <InvalidColumn />
                    </div>
                }
            },
            (label, ColumnState::Named(name)) => {
                let is_required =
                    ctx.props().is_last_column || ctx.props().get_is_required(ctx.props().idx);

                let remove_column = if is_required {
                    None
                } else {
                    Some(left_click(ctx.link().callback({
                        let event_name = name.to_owned();
                        move |event: MouseEvent| {
                            ActiveColumnMsg::DeactivateColumn(
                                event_name.to_owned(),
                                event.shift_key(),
                            )
                        }
                    })))
                };

                let ondragend = &ctx.props().ondragend.reform(|_| ());
                let ondragstart = ctx.link().callback({
                    let event_name = name.to_owned();
                    let presentation = ctx.props().presentation.clone();
                    move |event: DragEvent| {
                        if presentation.set_drag_image(&event) {
                            presentation.notify_drag_start(
                                event_name.to_string(),
                                DragEffect::from_drag(&event, DragTarget::Active),
                            );
                        }

                        MouseLeave(false)
                    }
                });

                let onmouseout = ctx.link().callback(|_| MouseLeave(true));
                let onmouseover = ctx
                    .link()
                    .callback(|event: MouseEvent| MouseEnter(event.which() == 0));

                let is_expression = ctx.props().is_expression;
                let is_window = ctx.props().is_window;
                let show_edit_btn = ctx.props().show_edit_btn;
                let has_info = metadata.get_column_metadata(&name).is_some();
                let mut class = ctx.props().renderer.metadata().select_mode.css();
                if is_required {
                    class.push("required");
                };

                if !is_required {
                    class.push("shift-alt-icon");
                }

                html! {
                    <div
                        class={outer_classes}
                        data-label={label}
                        style={format!("--default-column-title:var(--psp-label--column-{path}--content)")}
                        data-index={ctx.props().idx.to_string()}
                        {onmouseover}
                        {onmouseout}
                        ondragenter={ondragenter.clone()}
                    >
                        { clear }
                        <span {class} onmousedown={remove_column} />
                        <ColumnSelectorColumnRow
                            name={name.clone()}
                            {col_type}
                            wrapper_class={classes}
                            wrapper_ref={&self.add_expression_ref}
                            ondragstart={Some(ondragstart)}
                            ondragend={Some(ondragend.clone())}
                            aggregate={ctx.props().is_aggregated.then(|| html! {
                                    <AggregateSelector
                                        column={name.clone()}
                                        aggregate={ctx.props().get_aggregate(&name)}
                                        renderer={&ctx.props().renderer}
                                        session={&ctx.props().session}
                                    />
                                })}
                            trailing={html! {
                                <ExprEditButton
                                    {is_window}
                                    name={name.clone()}
                                    on_open_expr_panel={&ctx.props().on_open_expr_panel}
                                    {is_expression}
                                    is_disabled={!show_edit_btn}
                                    is_editing={ctx.props().is_editing}
                                    {has_info}
                                />
                            }}
                        />
                    </div>
                }
            },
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

    fn get_is_required(&self, idx: usize) -> bool {
        let min_cols = self.renderer.metadata().min_config_columns.unwrap_or(0);
        idx < min_cols
            && (self
                .session
                .get_view_config()
                .columns
                .iter()
                .flatten()
                .count()
                == 1)
    }

    fn get_aggregate(&self, name: &str) -> Option<Aggregate> {
        self.view_config.aggregates.get(name).cloned()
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
