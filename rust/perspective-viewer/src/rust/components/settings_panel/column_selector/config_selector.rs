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

mod filter_column;
mod filter_dropdown;
mod sort_column;

use std::collections::HashSet;
use std::rc::Rc;

use perspective_client::config::{ViewConfig, *};
use yew::prelude::*;

use self::filter_column::*;
use self::sort_column::*;
use crate::components::columns::column_dropdown::{
    ColumnDropDownElement, ColumnDropDownPortal, InPlaceColumn,
};
use crate::components::columns::dragdrop_list::*;
use crate::components::columns::pivot_column::*;
use crate::components::settings_panel::column_selector::config_selector::filter_dropdown::{
    FilterDropDownElement, FilterDropDownPortal,
};
use crate::config::PluginStaticConfig;
use crate::presentation::{ColumnLocator, DragDropPropsStore, OpenColumnSettings, Presentation};
use crate::queries::has_column_settings;
use crate::renderer::*;
use crate::session::drag_drop_update::*;
use crate::session::*;
use crate::tasks::{apply_and_render, close_column_settings_if_displaced};
use crate::ui::{Select, SelectItem};
use crate::utils::*;

#[derive(Clone, Properties)]
pub struct ConfigSelectorProps {
    pub onselect: Callback<()>,

    /// Opens a pivot column's settings, so its format config is reachable.
    pub on_open_expr_panel: Callback<OpenColumnSettings>,

    /// The column whose settings sidebar is open, threaded as a VALUE prop so
    /// closing or retargeting the sidebar clears this pill's open indicator.
    pub selected_column: Option<ColumnLocator>,

    #[prop_or_default]
    pub ondragenter: Callback<()>,

    // State
    pub session: Session,
    pub renderer: Renderer,
    pub presentation: Presentation,
}

impl PartialEq for ConfigSelectorProps {
    fn eq(&self, other: &Self) -> bool {
        self.selected_column == other.selected_column
            && self.session == other.session
            && self.renderer == other.renderer
            && self.presentation == other.presentation
    }
}

/// Whether the active plugin can draw a `group_by` at all.
fn accepts_group_by(props: &ConfigSelectorProps) -> bool {
    let rollup_features = props
        .metadata()
        .get_features()
        .map(|x| x.get_group_rollup_modes())
        .unwrap_or_default();

    props
        .plugin_static_config()
        .accepts_group_by(&rollup_features)
}

#[derive(Debug)]
pub enum ConfigSelectorMsg {
    /// A store field the view read has changed.
    StoreChanged,

    DragOver(usize, DragTarget),
    DragLeave(DragTarget),
    Drop(String, DragTarget, DragEffect, usize),
    Close(usize, DragTarget),
    SetFilterValue(usize, String),
    TransposePivots,
    New(DragTarget, InPlaceColumn),
    UpdateGroupRollupMode(GroupRollupMode),
    UpdateSplitRollupMode(SplitRollupMode),
}

impl From<DragListEvent> for ConfigSelectorMsg {
    fn from(event: DragListEvent) -> Self {
        match event {
            DragListEvent::DragEnter(target, index) => Self::DragOver(index, target),
            DragListEvent::DragLeave(target) => Self::DragLeave(target),
            DragListEvent::Close(target, index) => Self::Close(index, target),
            DragListEvent::Create(target, column) => Self::New(target, column),
        }
    }
}

#[derive(Clone)]
pub struct ConfigSelector {
    filter_dropdown: FilterDropDownElement,
    column_dropdown: ColumnDropDownElement,
    _subscriptions: [Rc<Subscription>; 1],

    /// Re-renders this component when a store field its view read changes.
    tracker: Rc<Tracker>,
}

impl Component for ConfigSelector {
    type Message = ConfigSelectorMsg;
    type Properties = ConfigSelectorProps;

    fn create(ctx: &Context<Self>) -> Self {
        let cb = ctx
            .link()
            .callback(|x: (String, DragTarget, DragEffect, usize)| {
                ConfigSelectorMsg::Drop(x.0, x.1, x.2, x.3)
            });
        let drop_sub = Rc::new(ctx.props().presentation.drop_received.add_listener(cb));

        let filter_dropdown = FilterDropDownElement::new(ctx.props().session.clone());
        let column_dropdown = ColumnDropDownElement::new(ctx.props().session.clone());
        let _subscriptions = [drop_sub];
        let on_change = ctx.link().callback(|()| ConfigSelectorMsg::StoreChanged);
        Self {
            filter_dropdown,
            column_dropdown,
            _subscriptions,
            tracker: Rc::new(Tracker::new(on_change)),
        }
    }

    fn update(&mut self, ctx: &Context<Self>, msg: Self::Message) -> bool {
        match msg {
            ConfigSelectorMsg::StoreChanged => true,
            ConfigSelectorMsg::DragOver(index, action) => {
                let should_render = ctx.props().presentation.notify_drag_enter(action, index);
                if should_render {
                    ctx.props().ondragenter.emit(());
                }
                should_render
            },
            ConfigSelectorMsg::DragLeave(action) => {
                ctx.props().presentation.notify_drag_leave(action);
                true
            },
            ConfigSelectorMsg::Close(index, DragTarget::Sort) => {
                let mut sort = ctx.props().view_config().sort.clone();
                sort.remove(index);
                let sort = Some(sort);
                let config = ViewConfigUpdate {
                    sort,
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, config) {
                        spawn_owned("config-selector", task);
                    }
                }

                ctx.props().onselect.emit(());
                false
            },
            ConfigSelectorMsg::UpdateGroupRollupMode(mode) => {
                let config = ViewConfigUpdate {
                    group_rollup_mode: Some(mode),
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, config) {
                        spawn_owned("config-selector", task);
                    }
                }

                false
            },
            ConfigSelectorMsg::UpdateSplitRollupMode(mode) => {
                let config = ViewConfigUpdate {
                    split_rollup_mode: Some(mode),
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, config) {
                        spawn_owned("config-selector", task);
                    }
                }

                false
            },
            ConfigSelectorMsg::Close(index, DragTarget::GroupBy) => {
                if ctx.props().view_config().group_rollup_mode == GroupRollupMode::Total {
                    let requirements = ctx.props().renderer.metadata();

                    let rollup_features = ctx
                        .props()
                        .metadata()
                        .get_features()
                        .map(|x| x.get_group_rollup_modes())
                        .unwrap();

                    let group_rollups = requirements.get_group_rollups(&rollup_features);

                    ctx.link()
                        .send_message(ConfigSelectorMsg::UpdateGroupRollupMode(
                            group_rollups.first().cloned().unwrap(),
                        ));
                    false
                } else {
                    let mut group_by = ctx.props().view_config().group_by.clone();
                    group_by.remove(index);
                    let config = ViewConfigUpdate {
                        group_by: Some(group_by),
                        ..ViewConfigUpdate::default()
                    };

                    {
                        let session = ctx.props().session.clone();
                        let renderer = ctx.props().renderer.clone();
                        if let Ok(task) = apply_and_render(&session, &renderer, config) {
                            spawn_owned("config-selector", task);
                        }
                    }

                    ctx.props().onselect.emit(());
                    false
                }
            },
            ConfigSelectorMsg::Close(index, DragTarget::SplitBy) => {
                let mut split_by = ctx.props().view_config().split_by.clone();
                split_by.remove(index);
                let config = ViewConfigUpdate {
                    split_by: Some(split_by),
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, config) {
                        spawn_owned("config-selector", task);
                    }
                }

                ctx.props().onselect.emit(());
                false
            },
            ConfigSelectorMsg::Close(index, DragTarget::Filter) => {
                self.filter_dropdown.reset();
                let mut filter = ctx.props().view_config().filter.clone();
                filter.remove(index);
                let config = ViewConfigUpdate {
                    filter: Some(filter),
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, config) {
                        spawn_owned("config-selector", task);
                    }
                }

                ctx.props().onselect.emit(());
                false
            },
            ConfigSelectorMsg::Close(..) => false,
            ConfigSelectorMsg::Drop(_, DragTarget::GroupBy, ..)
                if !accepts_group_by(ctx.props()) =>
            {
                false
            },
            ConfigSelectorMsg::Drop(column, action, effect, index)
                if action != DragTarget::Active && !action.is_staged() =>
            {
                let col_type = ctx
                    .props()
                    .metadata()
                    .get_column_table_type(column.as_str())
                    .unwrap();
                let update = ctx.props().view_config().create_drag_drop_update(
                    column,
                    col_type,
                    index,
                    action,
                    effect,
                    &ctx.props().renderer.metadata(),
                    ctx.props().metadata().get_features().unwrap(),
                );

                close_column_settings_if_displaced(
                    &ctx.props().presentation,
                    &ctx.props().renderer,
                    &ctx.props().metadata(),
                    &ctx.props().view_config(),
                    &update,
                );

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, update) {
                        spawn_owned("config-selector", task);
                    }
                }

                ctx.props().onselect.emit(());
                false
            },
            ConfigSelectorMsg::Drop(_, _, DragEffect::Move(action), _)
                if action != DragTarget::Active =>
            {
                true
            },
            ConfigSelectorMsg::Drop(..) => false,
            ConfigSelectorMsg::TransposePivots => {
                let mut view_config = (*ctx.props().view_config()).clone();
                std::mem::swap(&mut view_config.group_by, &mut view_config.split_by);

                let update = ViewConfigUpdate {
                    group_by: Some(view_config.group_by),
                    split_by: Some(view_config.split_by),
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, update) {
                        spawn_owned("config-selector", task);
                    }
                }
                ctx.props().onselect.emit(());
                false
            },

            ConfigSelectorMsg::SetFilterValue(index, input) => {
                let mut filter = ctx.props().view_config().filter.clone();

                // TODO Can't special case these - need to make this part of the
                // Features API.
                let update = if filter[index].op() == "in" || filter[index].op() == "not in" {
                    let current = filter[index].term().to_string();
                    let mut tokens = current.split(',').collect::<Vec<_>>();
                    tokens.pop();
                    tokens.push(&input);
                    *filter[index].term_mut() = FilterTerm::Array(
                        tokens
                            .iter()
                            .map(|x| Scalar::String(x.trim().to_owned()))
                            .collect(),
                    );

                    let filter = Some(filter);
                    ViewConfigUpdate {
                        filter,
                        ..ViewConfigUpdate::default()
                    }
                } else {
                    *filter[index].term_mut() = FilterTerm::Scalar(Scalar::String(input));
                    let filter = Some(filter);
                    ViewConfigUpdate {
                        filter,
                        ..ViewConfigUpdate::default()
                    }
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, update) {
                        spawn_owned("config-selector", task);
                    }
                }

                false
            },
            ConfigSelectorMsg::New(DragTarget::GroupBy, InPlaceColumn::Column(col)) => {
                let mut view_config = (*ctx.props().view_config()).clone();
                view_config.group_by.push(col);
                let update = ViewConfigUpdate {
                    group_by: Some(view_config.group_by),
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, update) {
                        spawn_owned("config-selector", task);
                    }
                }

                ctx.props().onselect.emit(());
                false
            },
            ConfigSelectorMsg::New(DragTarget::SplitBy, InPlaceColumn::Column(col)) => {
                let mut view_config = (*ctx.props().view_config()).clone();
                view_config.split_by.push(col);
                let update = ViewConfigUpdate {
                    split_by: Some(view_config.split_by),
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, update) {
                        spawn_owned("config-selector", task);
                    }
                }

                ctx.props().onselect.emit(());
                false
            },
            ConfigSelectorMsg::New(
                DragTarget::WindowSource
                | DragTarget::WindowOrderBy
                | DragTarget::WindowPartitionBy,
                _,
            ) => false,
            ConfigSelectorMsg::New(DragTarget::Filter, InPlaceColumn::Column(column)) => {
                let mut view_config = (*ctx.props().view_config()).clone();
                let op = ctx.props().default_op(column.as_str()).unwrap_or_default();
                view_config.filter.push(Filter::new(
                    &column,
                    &op,
                    FilterTerm::Scalar(Scalar::Null),
                ));

                let update = ViewConfigUpdate {
                    filter: Some(view_config.filter),
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, update) {
                        spawn_owned("config-selector", task);
                    }
                }

                ctx.props().onselect.emit(());
                false
            },
            ConfigSelectorMsg::New(DragTarget::Sort, InPlaceColumn::Column(col)) => {
                let mut view_config = (*ctx.props().view_config()).clone();
                view_config.sort.push(Sort(col, SortDir::Asc));
                let update = ViewConfigUpdate {
                    sort: Some(view_config.sort),
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, update) {
                        spawn_owned("config-selector", task);
                    }
                }

                ctx.props().onselect.emit(());
                false
            },
            ConfigSelectorMsg::New(DragTarget::GroupBy, InPlaceColumn::Expression(col)) => {
                let mut view_config = (*ctx.props().view_config()).clone();
                view_config.group_by.push(col.name.as_ref().to_owned());
                view_config.expressions.insert(&col);
                let update = ViewConfigUpdate {
                    group_by: Some(view_config.group_by),
                    expressions: Some(view_config.expressions),
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, update) {
                        spawn_owned("config-selector", task);
                    }
                }

                ctx.props().onselect.emit(());
                false
            },
            ConfigSelectorMsg::New(DragTarget::SplitBy, InPlaceColumn::Expression(col)) => {
                let mut view_config = (*ctx.props().view_config()).clone();
                view_config.split_by.push(col.name.as_ref().to_owned());
                view_config.expressions.insert(&col);
                let update = ViewConfigUpdate {
                    split_by: Some(view_config.split_by),
                    expressions: Some(view_config.expressions),
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, update) {
                        spawn_owned("config-selector", task);
                    }
                }

                ctx.props().onselect.emit(());
                false
            },
            ConfigSelectorMsg::New(DragTarget::Filter, InPlaceColumn::Expression(col)) => {
                let mut view_config = (*ctx.props().view_config()).clone();
                let column = col.name.as_ref();
                view_config.filter.push(Filter::new(
                    column,
                    &ctx.props()
                        .default_op(col.name.as_ref())
                        .unwrap_or_default(),
                    FilterTerm::Scalar(Scalar::Null),
                ));

                view_config.expressions.insert(&col);
                let update = ViewConfigUpdate {
                    filter: Some(view_config.filter),
                    expressions: Some(view_config.expressions),
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, update) {
                        spawn_owned("config-selector", task);
                    }
                }

                ctx.props().onselect.emit(());
                false
            },
            ConfigSelectorMsg::New(DragTarget::Sort, InPlaceColumn::Expression(col)) => {
                let mut view_config = (*ctx.props().view_config()).clone();
                view_config
                    .sort
                    .push(Sort(col.name.as_ref().to_owned(), SortDir::Asc));
                view_config.expressions.insert(&col);
                let update = ViewConfigUpdate {
                    sort: Some(view_config.sort),
                    expressions: Some(view_config.expressions),
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = ctx.props().session.clone();
                    let renderer = ctx.props().renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, update) {
                        spawn_owned("config-selector", task);
                    }
                }

                ctx.props().onselect.emit(());
                false
            },
            ConfigSelectorMsg::New(DragTarget::Active, _) => false,
        }
    }

    // /// Should not render on change, as this component only depends on
    // service /// state.
    // fn changed(&mut self, _ctx: &Context<Self>, _old: &Self::Properties) ->
    // bool {     false
    // }

    fn view(&self, ctx: &Context<Self>) -> Html {
        let ConfigSelectorProps {
            presentation,
            renderer,
            session,
            ..
        } = ctx.props();
        self.tracker.track(|| ctx.props().track());
        let config = &ctx.props().view_config();
        let columns_config = ctx.props().columns_config();

        // What the ACTIVE plugin says these pivots draw — the same
        // declaration the agent reads through `list_plugins`, so the
        // label a user sees and the role a model is told cannot drift.
        let plugin_roles = {
            let plugin = &ctx.props().plugin_static_config();
            (
                plugin.group_by_role.clone().map(AttrValue::from),
                plugin.split_by_role.clone().map(AttrValue::from),
            )
        };

        let has_config = |name: &str| {
            has_column_settings(name, config, &ctx.props().metadata(), &ctx.props().renderer)
        };

        let editing_column = match &ctx.props().selected_column {
            Some(ColumnLocator::Table(x))
            | Some(ColumnLocator::Expression(x))
            | Some(ColumnLocator::Window(x)) => Some(x.clone()),
            _ => None,
        };

        let transpose = left_click(ctx.link().callback(|_| ConfigSelectorMsg::TransposePivots));
        let column_dropdown = self.column_dropdown.clone();
        let mut class = classes!();

        if ctx.props().drag_column().is_some() {
            class.push("dragdrop-highlight");
        }

        if config.group_rollup_mode == GroupRollupMode::Total {
            class.push("group-rollup-mode-total");
        }

        let dragend = Callback::from({
            let presentation = presentation.clone();
            move |_event| presentation.notify_drag_end()
        });

        let metadata = &ctx.props().metadata();
        let features = metadata.get_features().unwrap();
        let requirements = renderer.metadata();
        let on_group_rollup_mode = ctx
            .link()
            .callback(ConfigSelectorMsg::UpdateGroupRollupMode);

        let rollup_features = metadata
            .get_features()
            .map(|x| x.get_group_rollup_modes())
            .unwrap();

        let group_rollups = requirements.get_group_rollups(&rollup_features);

        let on_split_rollup_mode = ctx
            .link()
            .callback(ConfigSelectorMsg::UpdateSplitRollupMode);

        let split_rollup_features = metadata
            .get_features()
            .map(|x| x.get_split_rollup_modes())
            .unwrap();

        let split_rollups = requirements.get_split_rollups(&split_rollup_features);

        html! {
            <>
                <div slot="top_panel" id="top_panel" {class} ondragend={dragend}>
                    <div class="pivot_controls">
                        if group_rollups.len() > 1 {
                            <Select<GroupRollupMode>
                                id="group_rollup_mode_selector"
                                wrapper_class="group_rollup_wrapper"
                                is_autosize=true
                                values={Rc::new(
                                group_rollups
                                    .iter()
                                    .map(|x| SelectItem::Option(*x))
                                    .collect(),
                            )}
                                selected={config.group_rollup_mode}
                                on_select={on_group_rollup_mode}
                            />
                        }
                        if !config.group_by.is_empty() && config.split_by.is_empty() {
                            <span
                                id="transpose_button"
                                class="rrow centered"
                                title="Transpose Pivots"
                                onmousedown={transpose.clone()}
                            />
                        }
                    </div>
                    if features.group_by {
                        <PivotSelector
                            name="group_by"
                            target={DragTarget::GroupBy}
                            role_label={plugin_roles.0.clone()}
                            disabled={config.group_rollup_mode == GroupRollupMode::Total}
                            is_invalid={!accepts_group_by(ctx.props())}
                            parent={ctx.link().clone()}
                            column_dropdown={column_dropdown.clone()}
                            exclude={config.group_by.iter().cloned().collect::<HashSet<_>>()}
                            is_dragover={ctx.props().presentation.is_dragover(DragTarget::GroupBy)}
                            {presentation}
                        >
                            { for config.group_by.iter().map(|group_by| {
                                html_nested! {
                                    <PivotColumn
                                        action={DragTarget::GroupBy}
                                        column={group_by.clone()}
                                        metadata={metadata.clone()}
                                        on_open_expr_panel={has_config(group_by)
                                            .then(|| ctx.props().on_open_expr_panel.clone())}
                                        is_editing={editing_column.as_deref() == Some(group_by.as_str())}
                                        {presentation}
                                        opt_session={session}
                                    >
                                    </PivotColumn>
                                }
                            }) }
                        </PivotSelector>
                    }
                    if features.split_by {
                        if !config.split_by.is_empty() || split_rollups.len() > 1 {
                            <div class="pivot_controls">
                                if split_rollups.len() > 1 {
                                    <Select<SplitRollupMode>
                                        id="split_rollup_mode_selector"
                                        wrapper_class="split_rollup_wrapper"
                                        is_autosize=true
                                        values={Rc::new(
                                        split_rollups
                                            .iter()
                                            .map(|x| SelectItem::Option(*x))
                                            .collect(),
                                    )}
                                        selected={config.split_rollup_mode}
                                        on_select={on_split_rollup_mode}
                                    />
                                }
                                if !config.split_by.is_empty() {
                                    <span
                                        id="transpose_button"
                                        class="rrow centered"
                                        title="Transpose Pivots"
                                        onmousedown={transpose}
                                    />
                                }
                            </div>
                        }
                        <PivotSelector
                            name="split_by"
                            target={DragTarget::SplitBy}
                            role_label={plugin_roles.1.clone()}
                            parent={ctx.link().clone()}
                            column_dropdown={column_dropdown.clone()}
                            exclude={config.split_by.iter().cloned().collect::<HashSet<_>>()}
                            is_dragover={presentation.is_dragover(DragTarget::SplitBy)}
                            {presentation}
                        >
                            { for config.split_by.iter().map(|split_by| {
                            html_nested! {
                                <PivotColumn
                                    action={ DragTarget::SplitBy }
                                    column={ split_by.clone() }
                                    metadata={metadata.clone()}
                                    on_open_expr_panel={has_config(split_by)
                                        .then(|| ctx.props().on_open_expr_panel.clone())}
                                    is_editing={editing_column.as_deref() == Some(split_by.as_str())}
                                    {presentation}
                                    opt_session={session}>
                                </PivotColumn>
                            }
                        }) }
                        </PivotSelector>
                    }
                    if features.sort {
                        <SortSelector
                            name="sort"
                            target={DragTarget::Sort}
                            allow_duplicates=true
                            parent={ctx.link().clone()}
                            column_dropdown={column_dropdown.clone()}
                            exclude={HashSet::new()}
                            is_dragover={presentation.is_dragover(DragTarget::Sort).map(|(index, name)| {
                            (index, Sort(name, SortDir::Asc))
                        })}
                            {presentation}
                        >
                            { for config.sort.iter().enumerate().map(|(idx, sort)| {
                            html_nested! {
                                <SortColumn
                                    idx={ idx }
                                    sort={ sort.clone() }
                                    {presentation}
                                    {renderer}
                                    {session}>
                                </SortColumn>
                            }
                        }) }
                        </SortSelector>
                    }
                    if !features.filter_ops.is_empty() {
                        <FilterSelector
                            name="filter"
                            target={DragTarget::Filter}
                            allow_duplicates=true
                            parent={ctx.link().clone()}
                            {column_dropdown}
                            exclude={HashSet::new()}
                            is_dragover={presentation.is_dragover(DragTarget::Filter).map(|(index, name)| {
                            (index, Filter::new(&name, "", FilterTerm::Scalar(Scalar::Null)))
                        })}
                            {presentation}
                        >
                            { for config.filter.iter().enumerate().map(|(idx, filter)| {
                                let filter_keydown = ctx.link()
                                    .callback(move |txt| ConfigSelectorMsg::SetFilterValue(idx, txt));

                                let column = filter.column();
                                let is_datetime = metadata.get_column_table_type(column)
                                    == Some(ColumnType::Datetime);

                                let time_zone = if is_datetime {
                                    let stored = columns_config.get(column);
                                    renderer.column_time_zone(config, session, column, stored)
                                } else {
                                    String::new()
                                };

                                html_nested! {
                                    <FilterColumn
                                        idx={ idx }
                                        filter_dropdown={ &self.filter_dropdown }
                                        filter={ filter.clone() }
                                        on_keydown={ filter_keydown }
                                        {time_zone}
                                        {presentation}
                                        {renderer}
                                        {session}>
                                    </FilterColumn>
                                }
                            }) }
                        </FilterSelector>
                    }
                </div>
                <ColumnDropDownPortal element={self.column_dropdown.clone()} />
                <FilterDropDownPortal element={self.filter_dropdown.clone()} />
            </>
        }
    }
}

impl ConfigSelectorProps {
    fn view_config(&self) -> PtrEqRc<ViewConfig> {
        self.session.store().config()
    }

    fn metadata(&self) -> SessionMetadataRc {
        self.session.store().metadata()
    }

    fn drag_column(&self) -> Option<String> {
        self.presentation.dragdrop().column()
    }

    fn plugin_static_config(&self) -> Rc<PluginStaticConfig> {
        self.renderer.store().config()
    }

    fn columns_config(&self) -> PtrEqRc<ColumnConfigMap> {
        self.renderer.store().columns_config()
    }

    /// Read every store field the view depends on.
    fn track(&self) {
        self.view_config();
        self.metadata();
        self.drag_column();
        self.plugin_static_config();
        self.columns_config();
    }

    fn default_op(&self, column: &str) -> Option<String> {
        let metadata = self.metadata();
        let features = metadata.get_features()?;
        let col_type = metadata.get_column_table_type(column)?;
        let first = features.default_op(col_type)?;
        Some(first.to_string())
    }
}

type PivotSelector = DragDropList<ConfigSelector, PivotColumn>;
type SortSelector = DragDropList<ConfigSelector, SortColumn>;
type FilterSelector = DragDropList<ConfigSelector, FilterColumn>;
