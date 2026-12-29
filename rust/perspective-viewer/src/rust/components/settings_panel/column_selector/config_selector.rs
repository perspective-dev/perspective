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
use perspective_ui::{Dispatch, Dyn, Scope, Value, View, after_commit, component, html, untracked};

use self::filter_column::*;
use self::filter_dropdown::{FilterDropDownElement, FilterDropDownPortal};
use self::sort_column::*;
use super::{ColumnSelectorMsg, Selector};
use crate::components::columns::column_dropdown::{ColumnDropDownElement, InPlaceColumn};
use crate::components::columns::column_views::{ColumnDropDownPortal, PivotColumn, primary};
use crate::components::columns::dragdrop_list::{DragDropList, DragListEvent};
use crate::components::settings_panel::Engines;
use crate::config::PluginStaticConfig;
use crate::presentation::{DragDropPropsStore, OpenColumnSettings, Presentation};
use crate::queries::has_column_settings;
use crate::renderer::*;
use crate::session::drag_drop_update::*;
use crate::session::*;
use crate::tasks::{apply_and_render, close_column_settings_if_displaced};
use crate::ui::form::{Select, SelectEntry};
use crate::ui::reducer::reducer;
use crate::utils::*;

/// The engines and handles a message acts on.
struct ConfigSelectorProps {
    onselect: Rc<dyn Fn()>,
    ondragenter: Rc<dyn Fn()>,
    filter_dropdown: FilterDropDownElement,
    session: Session,
    renderer: Renderer,
    presentation: Presentation,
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

/// Where the drag in progress is over each list.
#[derive(Clone, Default, PartialEq)]
struct Over {
    group_by: Option<(usize, String)>,
    split_by: Option<(usize, String)>,
    sort: Option<(usize, String)>,
    filter: Option<(usize, String)>,
}

impl Over {
    fn read(presentation: &Presentation) -> Self {
        Self {
            group_by: presentation.is_dragover(DragTarget::GroupBy),
            split_by: presentation.is_dragover(DragTarget::SplitBy),
            sort: presentation.is_dragover(DragTarget::Sort),
            filter: presentation.is_dragover(DragTarget::Filter),
        }
    }
}

/// Act on `msg`, and say whether the drag in progress is to be read again.
fn update(
    props: &ConfigSelectorProps,
    link: &Dispatch<ConfigSelectorMsg>,
    msg: ConfigSelectorMsg,
) -> bool {
    match msg {
        ConfigSelectorMsg::StoreChanged => true,
        ConfigSelectorMsg::DragOver(index, action) => {
            let should_render = props.presentation.notify_drag_enter(action, index);
            if should_render {
                (props.ondragenter)();
            }
            should_render
        },
        ConfigSelectorMsg::DragLeave(action) => {
            props.presentation.notify_drag_leave(action);
            true
        },
        ConfigSelectorMsg::Close(index, DragTarget::Sort) => {
            let mut sort = props.view_config().sort.clone();
            sort.remove(index);
            let sort = Some(sort);
            let config = ViewConfigUpdate {
                sort,
                ..ViewConfigUpdate::default()
            };

            {
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, config) {
                    spawn_owned("config-selector", task);
                }
            }

            (props.onselect)();
            false
        },
        ConfigSelectorMsg::UpdateGroupRollupMode(mode) => {
            let config = ViewConfigUpdate {
                group_rollup_mode: Some(mode),
                ..ViewConfigUpdate::default()
            };

            {
                let session = props.session.clone();
                let renderer = props.renderer.clone();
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
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, config) {
                    spawn_owned("config-selector", task);
                }
            }

            false
        },
        ConfigSelectorMsg::Close(index, DragTarget::GroupBy) => {
            if props.view_config().group_rollup_mode == GroupRollupMode::Total {
                let requirements = props.renderer.metadata();

                let rollup_features = props
                    .metadata()
                    .get_features()
                    .map(|x| x.get_group_rollup_modes())
                    .unwrap();

                let group_rollups = requirements.get_group_rollups(&rollup_features);

                link.send(ConfigSelectorMsg::UpdateGroupRollupMode(
                    group_rollups.first().cloned().unwrap(),
                ));
                false
            } else {
                let mut group_by = props.view_config().group_by.clone();
                group_by.remove(index);
                let config = ViewConfigUpdate {
                    group_by: Some(group_by),
                    ..ViewConfigUpdate::default()
                };

                {
                    let session = props.session.clone();
                    let renderer = props.renderer.clone();
                    if let Ok(task) = apply_and_render(&session, &renderer, config) {
                        spawn_owned("config-selector", task);
                    }
                }

                (props.onselect)();
                false
            }
        },
        ConfigSelectorMsg::Close(index, DragTarget::SplitBy) => {
            let mut split_by = props.view_config().split_by.clone();
            split_by.remove(index);
            let config = ViewConfigUpdate {
                split_by: Some(split_by),
                ..ViewConfigUpdate::default()
            };

            {
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, config) {
                    spawn_owned("config-selector", task);
                }
            }

            (props.onselect)();
            false
        },
        ConfigSelectorMsg::Close(index, DragTarget::Filter) => {
            props.filter_dropdown.reset();
            let mut filter = props.view_config().filter.clone();
            filter.remove(index);
            let config = ViewConfigUpdate {
                filter: Some(filter),
                ..ViewConfigUpdate::default()
            };

            {
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, config) {
                    spawn_owned("config-selector", task);
                }
            }

            (props.onselect)();
            false
        },
        ConfigSelectorMsg::Close(..) => false,
        ConfigSelectorMsg::Drop(_, DragTarget::GroupBy, ..) if !accepts_group_by(props) => false,
        ConfigSelectorMsg::Drop(column, action, effect, index)
            if action != DragTarget::Active && !action.is_staged() =>
        {
            let col_type = props
                .metadata()
                .get_column_table_type(column.as_str())
                .unwrap();
            let update = props.view_config().create_drag_drop_update(
                column,
                col_type,
                index,
                action,
                effect,
                &props.renderer.metadata(),
                props.metadata().get_features().unwrap(),
            );

            close_column_settings_if_displaced(
                &props.presentation,
                &props.renderer,
                &props.metadata(),
                &props.view_config(),
                &update,
            );

            {
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, update) {
                    spawn_owned("config-selector", task);
                }
            }

            (props.onselect)();
            false
        },
        ConfigSelectorMsg::Drop(_, _, DragEffect::Move(action), _)
            if action != DragTarget::Active =>
        {
            true
        },
        ConfigSelectorMsg::Drop(..) => false,
        ConfigSelectorMsg::TransposePivots => {
            let mut view_config = (*props.view_config()).clone();
            std::mem::swap(&mut view_config.group_by, &mut view_config.split_by);

            let update = ViewConfigUpdate {
                group_by: Some(view_config.group_by),
                split_by: Some(view_config.split_by),
                ..ViewConfigUpdate::default()
            };

            {
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, update) {
                    spawn_owned("config-selector", task);
                }
            }
            (props.onselect)();
            false
        },

        ConfigSelectorMsg::SetFilterValue(index, input) => {
            let mut filter = props.view_config().filter.clone();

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
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, update) {
                    spawn_owned("config-selector", task);
                }
            }

            false
        },
        ConfigSelectorMsg::New(DragTarget::GroupBy, InPlaceColumn::Column(col)) => {
            let mut view_config = (*props.view_config()).clone();
            view_config.group_by.push(col);
            let update = ViewConfigUpdate {
                group_by: Some(view_config.group_by),
                ..ViewConfigUpdate::default()
            };

            {
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, update) {
                    spawn_owned("config-selector", task);
                }
            }

            (props.onselect)();
            false
        },
        ConfigSelectorMsg::New(DragTarget::SplitBy, InPlaceColumn::Column(col)) => {
            let mut view_config = (*props.view_config()).clone();
            view_config.split_by.push(col);
            let update = ViewConfigUpdate {
                split_by: Some(view_config.split_by),
                ..ViewConfigUpdate::default()
            };

            {
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, update) {
                    spawn_owned("config-selector", task);
                }
            }

            (props.onselect)();
            false
        },
        ConfigSelectorMsg::New(
            DragTarget::WindowSource | DragTarget::WindowOrderBy | DragTarget::WindowPartitionBy,
            _,
        ) => false,
        ConfigSelectorMsg::New(DragTarget::Filter, InPlaceColumn::Column(column)) => {
            let mut view_config = (*props.view_config()).clone();
            let op = props.default_op(column.as_str()).unwrap_or_default();
            view_config
                .filter
                .push(Filter::new(&column, &op, FilterTerm::Scalar(Scalar::Null)));

            let update = ViewConfigUpdate {
                filter: Some(view_config.filter),
                ..ViewConfigUpdate::default()
            };

            {
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, update) {
                    spawn_owned("config-selector", task);
                }
            }

            (props.onselect)();
            false
        },
        ConfigSelectorMsg::New(DragTarget::Sort, InPlaceColumn::Column(col)) => {
            let mut view_config = (*props.view_config()).clone();
            view_config.sort.push(Sort(col, SortDir::Asc));
            let update = ViewConfigUpdate {
                sort: Some(view_config.sort),
                ..ViewConfigUpdate::default()
            };

            {
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, update) {
                    spawn_owned("config-selector", task);
                }
            }

            (props.onselect)();
            false
        },
        ConfigSelectorMsg::New(DragTarget::GroupBy, InPlaceColumn::Expression(col)) => {
            let mut view_config = (*props.view_config()).clone();
            view_config.group_by.push(col.name.as_ref().to_owned());
            view_config.expressions.insert(&col);
            let update = ViewConfigUpdate {
                group_by: Some(view_config.group_by),
                expressions: Some(view_config.expressions),
                ..ViewConfigUpdate::default()
            };

            {
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, update) {
                    spawn_owned("config-selector", task);
                }
            }

            (props.onselect)();
            false
        },
        ConfigSelectorMsg::New(DragTarget::SplitBy, InPlaceColumn::Expression(col)) => {
            let mut view_config = (*props.view_config()).clone();
            view_config.split_by.push(col.name.as_ref().to_owned());
            view_config.expressions.insert(&col);
            let update = ViewConfigUpdate {
                split_by: Some(view_config.split_by),
                expressions: Some(view_config.expressions),
                ..ViewConfigUpdate::default()
            };

            {
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, update) {
                    spawn_owned("config-selector", task);
                }
            }

            (props.onselect)();
            false
        },
        ConfigSelectorMsg::New(DragTarget::Filter, InPlaceColumn::Expression(col)) => {
            let mut view_config = (*props.view_config()).clone();
            let column = col.name.as_ref();
            view_config.filter.push(Filter::new(
                column,
                &props.default_op(col.name.as_ref()).unwrap_or_default(),
                FilterTerm::Scalar(Scalar::Null),
            ));

            view_config.expressions.insert(&col);
            let update = ViewConfigUpdate {
                filter: Some(view_config.filter),
                expressions: Some(view_config.expressions),
                ..ViewConfigUpdate::default()
            };

            {
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, update) {
                    spawn_owned("config-selector", task);
                }
            }

            (props.onselect)();
            false
        },
        ConfigSelectorMsg::New(DragTarget::Sort, InPlaceColumn::Expression(col)) => {
            let mut view_config = (*props.view_config()).clone();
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
                let session = props.session.clone();
                let renderer = props.renderer.clone();
                if let Ok(task) = apply_and_render(&session, &renderer, update) {
                    spawn_owned("config-selector", task);
                }
            }

            (props.onselect)();
            false
        },
        ConfigSelectorMsg::New(DragTarget::Active, _) => false,
    }
}

/// The view config and the features of the table it is a view of.
#[derive(Clone)]
struct Stores {
    engines: Dyn<Engines>,
}

impl Stores {
    fn config(&self) -> PtrEqRc<ViewConfig> {
        self.engines.get().session.store().config()
    }

    fn metadata(&self) -> SessionMetadataRc {
        self.engines.get().session.store().metadata()
    }

    fn plugin(&self) -> Rc<PluginStaticConfig> {
        self.engines.get().renderer.store().config()
    }

    fn group_rollups(&self) -> Vec<GroupRollupMode> {
        let rollup_features = self
            .metadata()
            .get_features()
            .map(|x| x.get_group_rollup_modes())
            .unwrap_or_default();

        self.engines
            .get()
            .renderer
            .metadata()
            .get_group_rollups(&rollup_features)
    }

    fn split_rollups(&self) -> Vec<SplitRollupMode> {
        let split_rollup_features = self
            .metadata()
            .get_features()
            .map(|x| x.get_split_rollup_modes())
            .unwrap_or_default();

        self.engines
            .get()
            .renderer
            .metadata()
            .get_split_rollups(&split_rollup_features)
    }

    fn accepts_group_by(&self) -> bool {
        let rollup_features = self
            .metadata()
            .get_features()
            .map(|x| x.get_group_rollup_modes())
            .unwrap_or_default();

        self.plugin().accepts_group_by(&rollup_features)
    }
}

/// The `group_by`, `split_by`, `sort` and `filter` lists of the view config.
#[component]
pub fn ConfigSelector(selector: Selector) -> View {
    let scope = Scope::current();
    let Selector {
        engines,
        presentation,
        ..
    } = selector.clone();

    let session = untracked(|| engines.get().session);
    let filter_dropdown = FilterDropDownElement::new(session.clone());
    let column_dropdown = ColumnDropDownElement::new(session);
    let (over, link) = reducer(&scope, Value(Over::read(&presentation)), {
        let engines = engines.clone();
        let presentation = presentation.clone();
        let filter_dropdown = filter_dropdown.clone();
        let selector = selector.clone();
        move |over: &Value<Over>, msg, link: &Dispatch<ConfigSelectorMsg>| {
            let Engines { session, renderer } = untracked(|| engines.get());
            let props = ConfigSelectorProps {
                onselect: Rc::new({
                    let link = selector.link.clone();
                    move || link.send(ColumnSelectorMsg::Redraw)
                }),
                ondragenter: Rc::new({
                    let selector = selector.clone();
                    move || selector.redraw_later()
                }),
                filter_dropdown: filter_dropdown.clone(),
                session,
                renderer,
                presentation: presentation.clone(),
            };

            if update(&props, link, msg) {
                Value(Over::read(&presentation))
            } else {
                over.clone()
            }
        }
    });

    let drop_sub = presentation.drop_received.add_listener({
        let link = link.clone();
        move |x: (String, DragTarget, DragEffect, usize)| {
            link.send(ConfigSelectorMsg::Drop(x.0, x.1, x.2, x.3))
        }
    });

    scope.on_cleanup(move || drop(drop_sub));
    scope.effect({
        let engines = engines.clone();
        let presentation = presentation.clone();
        let link = link.clone();
        move || {
            let Engines { session, renderer } = engines.get();
            session.store().config();
            session.store().metadata();
            presentation.dragdrop().column();
            renderer.store().config();
            renderer.store().columns_config();
            let link = link.clone();
            after_commit(move || link.send(ConfigSelectorMsg::StoreChanged));
        }
    });

    let stores = Stores { engines };

    let class = {
        let stores = stores.clone();
        let presentation = presentation.clone();
        move || {
            let mut class = vec![];
            if presentation.dragdrop().column().is_some() {
                class.push("dragdrop-highlight");
            }

            if stores.config().group_rollup_mode == GroupRollupMode::Total {
                class.push("group-rollup-mode-total");
            }

            (!class.is_empty()).then(|| class.join(" "))
        }
    };

    let dragend = move |_: web_sys::DragEvent| presentation.notify_drag_end();

    let transpose: Rc<dyn Fn()> = Rc::new({
        let link = link.clone();
        move || link.send(ConfigSelectorMsg::TransposePivots)
    });

    let on_event: Rc<dyn Fn(DragListEvent)> = Rc::new({
        let link = link.clone();
        move |event| link.send(event.into())
    });

    let features = {
        let stores = stores.clone();
        move || stores.metadata().get_features().cloned()
    };

    let has_group_rollups = {
        let stores = stores.clone();
        move || stores.group_rollups().len() > 1
    };

    let has_split_rollups = {
        let stores = stores.clone();
        move || stores.split_rollups().len() > 1
    };

    let has_group_transpose = {
        let stores = stores.clone();
        move || {
            let config = stores.config();
            !config.group_by.is_empty() && config.split_by.is_empty()
        }
    };

    let has_split_by = {
        let stores = stores.clone();
        Dyn::new(move || !stores.config().split_by.is_empty())
    };

    let has_split_controls = {
        let has_split_by = has_split_by.clone();
        let has_split_rollups = has_split_rollups.clone();
        move || has_split_by.get() || has_split_rollups()
    };

    let has_group_by_list = {
        let features = features.clone();
        move || features().is_some_and(|x| x.group_by)
    };

    let has_split_by_list = {
        let features = features.clone();
        move || features().is_some_and(|x| x.split_by)
    };

    let has_sort_list = {
        let features = features.clone();
        move || features().is_some_and(|x| x.sort)
    };

    let has_filter_list = move || features().is_some_and(|x| !x.filter_ops.is_empty());
    let lists = Lists {
        selector,
        stores,
        over,
        link,
        column_dropdown: column_dropdown.clone(),
        filter_dropdown: filter_dropdown.clone(),
        on_event,
    };

    html! {
        <div slot="top_panel" id="top_panel" ondragend={dragend} class={class()}>
            <div class="pivot_controls">
                if has_group_rollups() {
                    {..lists.group_rollup_select()}
                }
                if has_group_transpose() {
                    {..transpose_button(&transpose)}
                }
            </div>
            if has_group_by_list() {
                {..lists.pivot_list(DragTarget::GroupBy)}
            }
            if has_split_by_list() {
                if has_split_controls() {
                    <div class="pivot_controls">
                        if has_split_rollups() {
                            {..lists.split_rollup_select()}
                        }
                        if has_split_by.get() {
                            {..transpose_button(&transpose)}
                        }
                    </div>
                }
                {..lists.pivot_list(DragTarget::SplitBy)}
            }
            if has_sort_list() {
                {..lists.sort_list()}
            }
            if has_filter_list() {
                {..lists.filter_list()}
            }
        </div>
        <ColumnDropDownPortal element={column_dropdown} />
        <FilterDropDownPortal element={filter_dropdown} />
    }
}

fn transpose_button(transpose: &Rc<dyn Fn()>) -> View {
    let transpose = transpose.clone();
    html! {
        <span
            id="transpose_button"
            title="Transpose Pivots"
            onmousedown={primary(move || transpose())}
            class="rrow centered"
        />
    }
}

/// What the four lists share.
#[derive(Clone)]
struct Lists {
    selector: Selector,
    stores: Stores,
    over: perspective_ui::State<Over>,
    link: Dispatch<ConfigSelectorMsg>,
    column_dropdown: ColumnDropDownElement,
    filter_dropdown: FilterDropDownElement,
    on_event: Rc<dyn Fn(DragListEvent)>,
}

impl Lists {
    fn group_rollup_select(&self) -> View {
        let entries = {
            let stores = self.stores.clone();
            move || {
                Rc::new(
                    stores
                        .group_rollups()
                        .iter()
                        .map(|x| SelectEntry::Option(x.to_string()))
                        .collect::<Vec<_>>(),
                )
            }
        };

        let selected = {
            let stores = self.stores.clone();
            move || stores.config().group_rollup_mode.to_string()
        };

        let on_select: Rc<dyn Fn(usize)> = Rc::new({
            let stores = self.stores.clone();
            let link = self.link.clone();
            move |index| {
                if let Some(mode) = untracked(|| stores.group_rollups().get(index).copied()) {
                    link.send(ConfigSelectorMsg::UpdateGroupRollupMode(mode));
                }
            }
        });

        html! {
            <Select
                id={"group_rollup_mode_selector"}
                wrapper_class="group_rollup_wrapper"
                is_autosize={true}
                entries={entries}
                selected={selected}
                on_select={on_select.clone()}
            />
        }
    }

    fn split_rollup_select(&self) -> View {
        let entries = {
            let stores = self.stores.clone();
            move || {
                Rc::new(
                    stores
                        .split_rollups()
                        .iter()
                        .map(|x| SelectEntry::Option(x.to_string()))
                        .collect::<Vec<_>>(),
                )
            }
        };

        let selected = {
            let stores = self.stores.clone();
            move || stores.config().split_rollup_mode.to_string()
        };

        let on_select: Rc<dyn Fn(usize)> = Rc::new({
            let stores = self.stores.clone();
            let link = self.link.clone();
            move |index| {
                if let Some(mode) = untracked(|| stores.split_rollups().get(index).copied()) {
                    link.send(ConfigSelectorMsg::UpdateSplitRollupMode(mode));
                }
            }
        });

        html! {
            <Select
                id={"split_rollup_mode_selector"}
                wrapper_class="split_rollup_wrapper"
                is_autosize={true}
                entries={entries}
                selected={selected}
                on_select={on_select.clone()}
            />
        }
    }

    /// The `group_by` or `split_by` list.
    fn pivot_list(&self, target: DragTarget) -> View {
        let is_group_by = target == DragTarget::GroupBy;
        let items = {
            let stores = self.stores.clone();
            Dyn::new(move || {
                let config = stores.config();
                if is_group_by {
                    config.group_by.clone()
                } else {
                    config.split_by.clone()
                }
            })
        };

        let exclude = {
            let items = items.clone();
            move || items.get().into_iter().collect::<HashSet<_>>()
        };

        let is_dragover = {
            let over = self.over.clone();
            move || {
                let over = over.value();
                if is_group_by {
                    over.group_by
                } else {
                    over.split_by
                }
            }
        };

        let role_label = {
            let stores = self.stores.clone();
            move || {
                let plugin = stores.plugin();
                if is_group_by {
                    plugin.group_by_role.clone()
                } else {
                    plugin.split_by_role.clone()
                }
            }
        };

        let disabled = {
            let stores = self.stores.clone();
            move || is_group_by && stores.config().group_rollup_mode == GroupRollupMode::Total
        };

        let is_invalid = {
            let stores = self.stores.clone();
            move || is_group_by && !stores.accepts_group_by()
        };

        let row: Rc<dyn Fn(usize, String) -> View> = Rc::new({
            let this = self.clone();
            move |_, column| this.pivot_row(target, column)
        });

        html! {
            <DragDropList
                name={if is_group_by { "group_by" } else { "split_by" }}
                target={target}
                role_label={role_label}
                disabled={disabled}
                is_invalid={is_invalid}
                on_event={self.on_event.clone()}
                column_dropdown={self.column_dropdown.clone()}
                exclude={exclude}
                is_dragover={is_dragover}
                presentation={self.selector.presentation.clone()}
                items={items}
                row={row.clone()}
            />
        }
    }

    fn pivot_row(&self, target: DragTarget, column: String) -> View {
        let stores = self.stores.clone();
        let has_config = {
            let stores = stores.clone();
            let column = column.clone();
            move || {
                let renderer = stores.engines.get().renderer;
                Some(has_column_settings(
                    &column,
                    &stores.config(),
                    &stores.metadata(),
                    &renderer,
                ))
            }
        };

        let pill = {
            let selector = self.selector.clone();
            move |has_config: bool| {
                let on_open: Option<Rc<dyn Fn(OpenColumnSettings)>> =
                    has_config.then(|| selector.on_open_expr_panel.clone());

                let is_editing = {
                    let selector = selector.clone();
                    let column = column.clone();
                    move || selector.editing_column().as_deref() == Some(column.as_str())
                };

                let metadata = {
                    let stores = stores.clone();
                    move || stores.metadata()
                };

                html! {
                    <PivotColumn
                        action={target}
                        column={column.clone()}
                        metadata={metadata}
                        on_open?={on_open.clone()}
                        is_editing={is_editing}
                        presentation={selector.presentation.clone()}
                    />
                }
            }
        };

        html! {
            for has_config in has_config() {
                {..pill(has_config)}
            }
        }
    }

    fn sort_list(&self) -> View {
        let items = {
            let stores = self.stores.clone();
            move || {
                stores
                    .config()
                    .sort
                    .iter()
                    .map(|x| x.0.clone())
                    .collect::<Vec<_>>()
            }
        };

        let duplicates = {
            let stores = self.stores.clone();
            move || {
                Some(
                    stores
                        .config()
                        .sort
                        .iter()
                        .map(|x| x.1 == SortDir::Asc)
                        .collect::<Vec<_>>(),
                )
            }
        };

        let is_dragover = {
            let over = self.over.clone();
            move || over.value().sort
        };

        let row: Rc<dyn Fn(usize, String) -> View> = Rc::new({
            let selector = self.selector.clone();
            move |idx, column| {
                html! {
                    <SortColumn
                        idx={idx}
                        column={column}
                        presentation={selector.presentation.clone()}
                        engines={selector.engines.clone()}
                    />
                }
            }
        });

        html! {
            <DragDropList
                name="sort"
                target={DragTarget::Sort}
                allow_duplicates={true}
                on_event={self.on_event.clone()}
                column_dropdown={self.column_dropdown.clone()}
                exclude={HashSet::new}
                is_dragover={is_dragover}
                presentation={self.selector.presentation.clone()}
                items={items}
                duplicates={duplicates}
                row={row.clone()}
            />
        }
    }

    fn filter_list(&self) -> View {
        let items = {
            let stores = self.stores.clone();
            move || {
                stores
                    .config()
                    .filter
                    .iter()
                    .map(|x| x.column().to_owned())
                    .collect::<Vec<_>>()
            }
        };

        let duplicates = {
            let stores = self.stores.clone();
            move || Some(vec![false; stores.config().filter.len()])
        };

        let is_dragover = {
            let over = self.over.clone();
            move || over.value().filter
        };

        let row: Rc<dyn Fn(usize, String) -> View> = Rc::new({
            let this = self.clone();
            move |idx, column| {
                let filter_keydown: Rc<dyn Fn(String)> = Rc::new({
                    let link = this.link.clone();
                    move |txt| link.send(ConfigSelectorMsg::SetFilterValue(idx, txt))
                });

                html! {
                    <FilterColumn
                        idx={idx}
                        column={column}
                        filter_dropdown={this.filter_dropdown.clone()}
                        on_keydown={filter_keydown.clone()}
                        presentation={this.selector.presentation.clone()}
                        engines={this.selector.engines.clone()}
                    />
                }
            }
        });

        html! {
            <DragDropList
                name="filter"
                target={DragTarget::Filter}
                allow_duplicates={true}
                on_event={self.on_event.clone()}
                column_dropdown={self.column_dropdown.clone()}
                exclude={HashSet::new}
                is_dragover={is_dragover}
                presentation={self.selector.presentation.clone()}
                items={items}
                duplicates={duplicates}
                row={row.clone()}
            />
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

    fn plugin_static_config(&self) -> Rc<PluginStaticConfig> {
        self.renderer.store().config()
    }

    fn default_op(&self, column: &str) -> Option<String> {
        let metadata = self.metadata();
        let features = metadata.get_features()?;
        let col_type = metadata.get_column_table_type(column)?;
        let first = features.default_op(col_type)?;
        Some(first.to_string())
    }
}
