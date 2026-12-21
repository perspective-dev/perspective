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

use crate::components::columns::expr_edit_button::*;
use crate::components::columns::type_icon::TypeIcon;
use crate::config::ColumnSelectMode;
use crate::presentation::{OpenColumnSettings, Presentation};
use crate::renderer::*;
use crate::session::aggregate_hints_update::*;
use crate::session::*;
use crate::tasks::apply_and_render;
use crate::utils::*;

#[derive(Clone, Properties)]
pub struct InactiveColumnProps {
    /// This column's index in its list.
    pub idx: usize,

    /// Is this column visible?
    pub visible: bool,

    /// Column name
    pub name: String,

    /// Is the expression/config panel open for this column?
    pub is_editing: bool,

    /// Whether this column is an expression column.  Computed by the parent
    /// so that changes to session metadata trigger a re-render via prop diff.
    #[prop_or_default]
    pub is_expression: bool,

    /// Whether this column is a window column.
    #[prop_or_default]
    pub is_window: bool,

    /// `dragend` event`.
    pub ondragend: Callback<()>,

    /// Fires when this column's select button is sclicked.
    pub onselect: Callback<()>,

    /// Fires when this column's expression/config button is clicked.
    pub on_open_expr_panel: Callback<OpenColumnSettings>,

    /// The view config as the column selector shows it.
    pub view_config: PtrEqRc<ViewConfig>,

    // State
    pub presentation: Presentation,
    pub session: Session,
    pub renderer: Renderer,
}

impl PartialEq for InactiveColumnProps {
    fn eq(&self, rhs: &Self) -> bool {
        self.idx == rhs.idx
            && self.visible == rhs.visible
            && self.name == rhs.name
            && self.is_editing == rhs.is_editing
            && self.is_expression == rhs.is_expression
            && self.is_window == rhs.is_window
            && self.view_config == rhs.view_config
            && self.session == rhs.session
    }
}

pub enum InactiveColumnMsg {
    ActivateColumn(bool),
    MouseEnter(bool),
    MouseLeave(bool),

    /// A store field the view read has changed.
    StoreChanged,
}

use InactiveColumnMsg::*;

pub struct InactiveColumn {
    add_expression_ref: NodeRef,
    mouseover: bool,

    /// Re-renders this component when a store field its view read changes.
    tracker: Tracker,
}

impl Component for InactiveColumn {
    type Message = InactiveColumnMsg;
    type Properties = InactiveColumnProps;

    fn create(ctx: &Context<Self>) -> Self {
        Self {
            add_expression_ref: NodeRef::default(),
            mouseover: false,
            tracker: Tracker::new(ctx.link().callback(|()| StoreChanged)),
        }
    }

    fn update(&mut self, ctx: &Context<Self>, msg: InactiveColumnMsg) -> bool {
        match msg {
            StoreChanged => true,
            ActivateColumn(shift_key) => {
                ctx.props()
                    .activate_column(ctx.props().name.to_owned(), shift_key);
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
        }
    }

    fn view(&self, ctx: &Context<Self>) -> Html {
        let metadata = self
            .tracker
            .track(|| ctx.props().session.store().metadata());

        let col_type = metadata
            .get_column_table_type(&ctx.props().name)
            .unwrap_or(ColumnType::String);

        let add_column =
            left_click(ctx.link().callback(|event: MouseEvent| {
                InactiveColumnMsg::ActivateColumn(event.shift_key())
            }));

        let ondragend = ctx.props().ondragend.reform(|_| {});
        let ondragstart = ctx.link().callback({
            let event_name = ctx.props().name.to_owned();
            let presentation = ctx.props().presentation.clone();
            move |event: DragEvent| {
                if presentation.set_drag_image(&event) {
                    presentation.notify_drag_start(event_name.to_string(), DragEffect::Copy(None));
                }

                MouseLeave(true)
            }
        });

        let onmouseout = ctx.link().callback(|_| MouseLeave(true));
        let onmouseover = ctx
            .link()
            .callback(|event: MouseEvent| MouseEnter(event.which() == 0));

        let is_expression = ctx.props().is_expression;
        let is_window = ctx.props().is_window;
        let has_info = metadata.get_column_metadata(&ctx.props().name).is_some();

        let mut is_active_class = ctx.props().renderer.metadata().select_mode.css();
        is_active_class.push("shift-alt-icon");
        let mut class = classes!("column-selector-column");
        if !ctx.props().visible {
            class.push("column-selector-column-hidden");
        }

        if self.mouseover {
            class.push("dragdrop-hover");
        }

        html! {
            <div {class} {onmouseover} {onmouseout} data-index={ctx.props().idx.to_string()}>
                <span class={is_active_class} onmousedown={add_column} />
                <div
                    ref={&self.add_expression_ref}
                    class="column-selector-draggable column-selector-column-title"
                    draggable="true"
                    {ondragstart}
                    {ondragend}
                >
                    <div class="column-selector-column-border">
                        <span class="drag-handle icon" />
                        <TypeIcon ty={col_type} />
                        <span class="column_name">{ ctx.props().name.clone() }</span>
                        <span class="column-selector--spacer" />
                        <ExprEditButton
                            name={ctx.props().name.clone()}
                            on_open_expr_panel={&ctx.props().on_open_expr_panel}
                            {is_expression}
                            {is_window}
                            is_disabled={!(is_expression || is_window || has_info)}
                            is_editing={ctx.props().is_editing}
                            {has_info}
                        />
                    </div>
                </div>
            </div>
        }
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

        // Do this outside the loop so errors dont just become noops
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
