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

mod active_column;
mod add_expression_button;
mod config_selector;
mod derived_control;
mod inactive_column;

use std::cell::RefCell;
use std::iter::*;
use std::rc::Rc;

use perspective_client::config::{ColumnType, ViewConfig, ViewConfigUpdate};
use perspective_ui::{
    Dispatch, Dyn, Memo, NodeRef, Scope, Value, View, after_commit, component, html, untracked,
};
use web_sys::*;

use self::active_column::*;
use self::add_expression_button::AddExpressionButton;
use self::config_selector::ConfigSelector;
use self::derived_control::DerivedControl;
use self::inactive_column::*;
use super::Engines;
use crate::components::columns::column_dropdown::ColumnDropDownElement;
use crate::components::columns::column_views::{ColumnDropDownPortal, primary};
use crate::config::PluginStaticConfig;
use crate::presentation::{ColumnLocator, DragDropPropsStore, OpenColumnSettings, Presentation};
use crate::queries::{ActiveColumnStateData, ColumnsIteratorSet};
use crate::renderer::*;
use crate::session::aggregate_hints_update::*;
use crate::session::drag_drop_update::*;
use crate::session::duplicate_column_update::*;
use crate::session::*;
use crate::tasks::{apply_and_render, close_column_settings_if_displaced};
use crate::ui::Orientation;
use crate::ui::containers::scroll_panel::{ScrollItem, ScrollPanel};
use crate::ui::containers::split_panel::SplitPanes;
use crate::ui::dragdrop::{drag_enter, drag_leave};
use crate::ui::reducer::reducer;
use crate::utils::*;
use crate::workspace::Workspace;

/// The engines and handles a message acts on.
struct ColumnSelectorProps {
    session: Session,
    renderer: Renderer,
    presentation: Presentation,
}

impl ColumnSelectorProps {
    fn view_config(&self) -> PtrEqRc<ViewConfig> {
        self.session.store().config()
    }

    fn metadata(&self) -> SessionMetadataRc {
        self.session.store().metadata()
    }

    fn plugin_static_config(&self) -> Rc<PluginStaticConfig> {
        self.renderer.store().config()
    }
}

#[derive(Debug)]
pub enum ColumnSelectorMsg {
    /// A store field the view read has changed.
    StoreChanged,

    /// Reads the drag in progress again; sent by `ConfigSelector` and the
    /// column rows after they change the view config or the drag.
    Redraw,
    HoverActiveIndex(Option<usize>),
    Drop((String, DragTarget, DragEffect, usize)),

    /// Deactivate every active column but the plugin's required ones.
    ClearColumns,

    /// Activate every inactive column.
    AddAllColumns,
}

use ColumnSelectorMsg::*;

/// What the lists show of the drag in progress.
#[derive(Clone, Default, PartialEq)]
struct Drag {
    over: Option<(usize, String)>,
    is_copy: bool,
    column: Option<String>,
}

impl Drag {
    fn read(presentation: &Presentation) -> Self {
        Self {
            over: presentation.is_dragover(DragTarget::Active),
            is_copy: presentation.is_drag_copy_from(DragTarget::Active),
            column: presentation.get_drag_column(),
        }
    }
}

/// What an active column's slot holds.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Slot {
    Empty,
    Invalid,
    Named(String),
}

#[derive(Clone, PartialEq)]
pub struct ActiveRow {
    pub key: String,
    pub idx: usize,
    pub size_hint: f64,
    pub label: Option<String>,
    pub slot: Slot,
    pub is_dragover: bool,
    pub is_editing: bool,
    pub is_expression: bool,
    pub is_window: bool,
    pub is_modified: bool,
    pub is_required: bool,
    pub show_edit_btn: bool,
    pub has_info: bool,
    pub has_clear: bool,
    pub col_type: Option<ColumnType>,
}

#[derive(Clone, PartialEq)]
pub struct InactiveRow {
    pub name: String,
    pub idx: usize,
    pub visible: bool,
    pub is_editing: bool,
    pub is_expression: bool,
    pub is_window: bool,
    pub has_info: bool,
    pub col_type: ColumnType,
}

/// The rows of both lists.
#[derive(Clone, PartialEq)]
pub struct Lists {
    pub active: Vec<ActiveRow>,
    pub inactive: Vec<InactiveRow>,
    pub is_aggregated: bool,
    pub has_expressions: bool,
    pub select_mode: String,
    config_size_hint: f64,
}

/// What the column selector's rows share.
#[derive(Clone)]
pub struct Selector {
    pub engines: Dyn<Engines>,
    pub presentation: Presentation,
    pub workspace: Workspace,
    pub selected_column: Dyn<Option<ColumnLocator>>,
    pub on_open_expr_panel: Rc<dyn Fn(OpenColumnSettings)>,
    pub column_dropdown: ColumnDropDownElement,
    pub lists: Memo<Rc<Lists>>,
    pub link: Dispatch<ColumnSelectorMsg>,
}

/// Send `msg` once the event being handled has returned, so a drag handler
/// does not remove the element its event is on.
fn later(link: &Dispatch<ColumnSelectorMsg>, msg: ColumnSelectorMsg) {
    let link = link.clone();
    wasm_bindgen_futures::spawn_local(async move { link.send(msg) });
}

impl Selector {
    /// Read the drag in progress again, once the event being handled has
    /// returned.
    pub fn redraw_later(&self) {
        later(&self.link, Redraw);
    }

    /// The name of the column whose settings are open.
    pub fn editing_column(&self) -> Option<String> {
        match self.selected_column.get() {
            Some(ColumnLocator::Table(x))
            | Some(ColumnLocator::Expression(x))
            | Some(ColumnLocator::Window(x)) => Some(x),
            _ => None,
        }
    }
}

/// What `find` gives, which keeps its last value once `find` gives none.
pub fn held<T: Clone + PartialEq + 'static>(
    scope: &Scope,
    find: impl Fn() -> Option<T> + 'static,
) -> Option<Memo<T>> {
    let last = RefCell::new(untracked(&find)?);
    Some(scope.memo(move || {
        if let Some(next) = find() {
            *last.borrow_mut() = next;
        }

        last.borrow().clone()
    }))
}

/// The view config as the column selector shows it, which has every table
/// column active while `columns` is empty.
pub fn shown_config(session: &Session) -> PtrEqRc<ViewConfig> {
    let prop_config = session.store().config();
    let metadata = session.store().metadata();
    if prop_config.columns.is_empty() {
        if let Some(table_cols) = metadata.get_table_columns() {
            ViewConfig {
                columns: table_cols.iter().map(|c| Some(c.clone())).collect(),
                ..(*prop_config).clone()
            }
            .into()
        } else {
            prop_config
        }
    } else {
        prop_config
    }
}

/// Commit a duplicate of the column `source` at `index` of the active
/// columns.
fn duplicate_column(props: &ColumnSelectorProps, source: &str, index: usize) {
    let update = props.view_config().create_duplicate_column_update(
        source,
        index,
        &props.metadata(),
        &props.renderer.metadata(),
    );

    if let Ok(task) = apply_and_render(&props.session, &props.renderer, update) {
        spawn_owned("column-selector", task);
    }
}

/// The number of leading active columns "Clear" keeps: the plugin's required
/// columns, or one when it declares none.
fn kept_columns(plugin_static_config: &PluginStaticConfig) -> usize {
    plugin_static_config.min_config_columns.unwrap_or(0).max(1)
}

/// `columns` with `added` filling any empty required slot, then the tail from
/// the last named slot on, past any optional named slots left empty.
fn with_all_columns(
    columns: &[Option<String>],
    plugin_static_config: &PluginStaticConfig,
    added: Vec<String>,
) -> Vec<Option<String>> {
    let positional = plugin_static_config.positional_columns();
    let required = plugin_static_config
        .min_config_columns
        .unwrap_or(0)
        .min(positional);

    let mut added = added.into_iter();
    let mut head: Vec<Option<String>> = columns.iter().take(positional).cloned().collect();
    head.resize(positional, None);
    for slot in head.iter_mut().take(required) {
        if slot.is_none() {
            *slot = added.next();
        }
    }

    head.extend(
        columns
            .iter()
            .skip(positional)
            .filter(|x| x.is_some())
            .cloned(),
    );
    head.extend(added.map(Some));
    head
}

fn hint_aggregates(props: &ColumnSelectorProps, update: &mut ViewConfigUpdate) {
    let plugin = props.renderer.metadata();
    update.set_update_aggregate_hints(
        &props.metadata(),
        &props.view_config(),
        Some(&plugin),
        &plugin,
    );
}

/// Commit `columns` as the active columns, closing the column settings of a
/// column it removes.
fn apply_columns(props: &ColumnSelectorProps, columns: Vec<Option<String>>) {
    let mut update = ViewConfigUpdate {
        columns: Some(columns),
        ..ViewConfigUpdate::default()
    };

    hint_aggregates(props, &mut update);
    close_column_settings_if_displaced(
        &props.presentation,
        &props.renderer,
        &props.metadata(),
        &props.view_config(),
        &update,
    );

    if let Ok(task) = apply_and_render(&props.session, &props.renderer, update) {
        spawn_owned("column-selector", task);
    }
}

/// Act on `msg`, and say whether the drag in progress is to be read again.
fn update(props: &ColumnSelectorProps, msg: ColumnSelectorMsg) -> bool {
    match msg {
        StoreChanged => true,
        Redraw => true,
        HoverActiveIndex(Some(to_index)) => props
            .presentation
            .notify_drag_enter(DragTarget::Active, to_index),
        HoverActiveIndex(_) => {
            props.presentation.notify_drag_leave(DragTarget::Active);
            true
        },
        Drop((column, DragTarget::Active, DragEffect::Move(DragTarget::Active), index)) => {
            let is_invalid = {
                let config = &props.view_config();
                let from_index = config
                    .columns
                    .iter()
                    .position(|x| x.as_ref() == Some(&column));

                let min_cols = props.renderer.metadata().min_config_columns;
                let is_to_empty = !config
                    .columns
                    .get(index)
                    .map(|x| x.is_some())
                    .unwrap_or_default();

                min_cols
                    .and_then(|x| from_index.map(|fi| fi < x))
                    .unwrap_or_default()
                    && is_to_empty
            };

            if !is_invalid {
                let col_type = props
                    .metadata()
                    .get_column_table_type(column.as_str())
                    .unwrap();

                let mut update = props.view_config().create_drag_drop_update(
                    column,
                    col_type,
                    index,
                    DragTarget::Active,
                    DragEffect::Move(DragTarget::Active),
                    &props.renderer.metadata(),
                    props.metadata().get_features().unwrap(),
                );

                hint_aggregates(props, &mut update);
                close_column_settings_if_displaced(
                    &props.presentation,
                    &props.renderer,
                    &props.metadata(),
                    &props.view_config(),
                    &update,
                );

                if let Ok(task) = apply_and_render(&props.session, &props.renderer, update) {
                    spawn_owned("column-selector", task);
                }
            }

            true
        },
        Drop((column, DragTarget::Active, DragEffect::Copy(Some(DragTarget::Active)), index)) => {
            duplicate_column(props, &column, index);
            true
        },
        Drop((column, DragTarget::Active, effect, index)) => {
            let col_type = props
                .metadata()
                .get_column_table_type(column.as_str())
                .unwrap();

            let mut update = props.view_config().create_drag_drop_update(
                column,
                col_type,
                index,
                DragTarget::Active,
                effect,
                &props.renderer.metadata(),
                props.metadata().get_features().unwrap(),
            );

            hint_aggregates(props, &mut update);
            close_column_settings_if_displaced(
                &props.presentation,
                &props.renderer,
                &props.metadata(),
                &props.view_config(),
                &update,
            );

            if let Ok(task) = apply_and_render(&props.session, &props.renderer, update) {
                spawn_owned("column-selector", task);
            }

            true
        },
        Drop((_, _, DragEffect::Move(DragTarget::Active), _)) => true,
        Drop((..)) => true,
        ClearColumns => {
            let columns = &props.view_config().columns;
            let keep = kept_columns(&props.plugin_static_config());
            if columns.len() > keep {
                apply_columns(props, columns[..keep].to_vec());
            }

            false
        },
        AddAllColumns => {
            let view_config = props.view_config();
            let metadata = props.metadata();
            let iter = ColumnsIteratorSet::new(
                &view_config,
                &metadata,
                &props.renderer,
                &props.presentation,
            );

            let added: Vec<String> = iter
                .expression()
                .chain(iter.window())
                .chain(iter.inactive())
                .map(|x| x.name.to_owned())
                .collect();

            if !added.is_empty() {
                apply_columns(
                    props,
                    with_all_columns(
                        &props.view_config().columns,
                        &props.plugin_static_config(),
                        added,
                    ),
                );
            }

            false
        },
    }
}

/// The rows of both lists, for the view config, the plugin and the drag in
/// progress.
fn lists(engines: &Engines, selected_column: &Option<ColumnLocator>, drag: &Drag) -> Lists {
    let Engines { session, renderer } = engines;
    session.store().has_table();
    let metadata = session.store().metadata();
    let prop_config = session.store().config();
    let plugin = renderer.store().config();
    let columns_config = renderer.store().columns_config();
    let config = shown_config(session);
    let is_last_column = config.columns.len() == 1;
    let can_clear = config.columns.len() > kept_columns(&plugin);
    let is_aggregated = config.is_aggregated();
    let columns_iter = ColumnsIteratorSet::with_drag(
        &config,
        &metadata,
        renderer,
        drag.over.clone(),
        drag.is_copy,
    );

    let editing = match selected_column {
        Some(ColumnLocator::Table(x))
        | Some(ColumnLocator::Expression(x))
        | Some(ColumnLocator::Window(x)) => Some(x.as_str()),
        _ => None,
    };

    let config_size_hint = 28.0f64.mul_add(
        (config.group_by.len() + config.split_by.len() + config.filter.len() + config.sort.len())
            as f64,
        metadata
            .get_features()
            .map(|x| {
                let mut y = 0.0;
                if !x.filter_ops.is_empty() {
                    y += 1.0;
                }

                if x.group_by {
                    y += 1.0;
                }

                if x.split_by {
                    y += 1.0;
                }

                if x.sort {
                    y += 1.0;
                }

                y * 55.0
            })
            .unwrap_or_default(),
    );

    let min_cols = renderer.metadata().min_config_columns.unwrap_or(0);
    let is_only_column = prop_config.columns.iter().flatten().count() == 1;
    let mut named_count = plugin.config_column_names.len();
    let active = columns_iter
        .active()
        .enumerate()
        .map(|(idx, name)| {
            let size_hint = if named_count > 0 { 50.0 } else { 28.0 };
            named_count = named_count.saturating_sub(1);
            let key = name
                .get_name()
                .map(|x| x.to_owned())
                .unwrap_or_else(|| format!("__auto_{idx}__"));

            let is_dragover = matches!(name.state, ActiveColumnStateData::DragOver);
            let col_type = name
                .get_name()
                .and_then(|n| metadata.get_column_table_type(n))
                .or_else(|| {
                    if is_dragover {
                        drag.column
                            .as_ref()
                            .and_then(|c| metadata.get_column_table_type(c))
                    } else {
                        None
                    }
                });

            let is_expression = name
                .get_name()
                .map(|n| metadata.is_column_expression(n))
                .unwrap_or(false);

            let is_window = name
                .get_name()
                .map(|n| metadata.is_column_window(n))
                .unwrap_or(false);

            let can_render_styles =
                name.get_name().is_some() && renderer.can_render_column_styles();

            let has_metadata = name
                .get_name()
                .is_some_and(|n| metadata.get_column_metadata(n).is_some());

            let slot = match &name.state {
                ActiveColumnStateData::DragOver => {
                    drag.column.clone().map_or(Slot::Empty, Slot::Named)
                },
                ActiveColumnStateData::Column(name) => Slot::Named(name.to_owned()),
                ActiveColumnStateData::Required => Slot::Empty,
                ActiveColumnStateData::Invalid => Slot::Invalid,
            };

            ActiveRow {
                idx,
                size_hint,
                is_dragover,
                is_editing: editing == Some(key.as_str()),
                is_expression,
                is_window,
                is_modified: name
                    .get_name()
                    .and_then(|n| columns_config.get(n))
                    .is_some_and(|entry| !entry.is_empty()),
                is_required: is_last_column || (idx < min_cols && is_only_column),
                show_edit_btn: is_expression || is_window || can_render_styles || has_metadata,
                has_info: matches!(
                    &slot,
                    Slot::Named(x) if metadata.get_column_metadata(x).is_some()
                ),
                has_clear: idx == 0 && can_clear,
                col_type,
                label: name.label,
                slot,
                key,
            }
        })
        .collect();

    let inactive = columns_iter
        .expression()
        .chain(columns_iter.window())
        .chain(columns_iter.inactive())
        .enumerate()
        .map(|(idx, vc)| InactiveRow {
            idx,
            name: vc.name.to_owned(),
            visible: vc.is_visible,
            is_editing: editing == Some(vc.name),
            is_expression: metadata.is_column_expression(vc.name),
            is_window: metadata.is_column_window(vc.name),
            has_info: metadata.get_column_metadata(vc.name).is_some(),
            col_type: metadata
                .get_column_table_type(vc.name)
                .unwrap_or(ColumnType::String),
        })
        .collect();

    Lists {
        active,
        inactive,
        is_aggregated,
        has_expressions: metadata.get_features().is_some_and(|x| x.expressions),
        select_mode: renderer.metadata().select_mode.css().to_string(),
        config_size_hint,
    }
}

fn item(key: &str, size_hint: f64) -> ScrollItem {
    ScrollItem {
        key: key.to_owned(),
        size_hint,
    }
}

fn add_expression_item(lists: &Lists) -> ScrollItem {
    item(
        "__add_expression__",
        if lists.has_expressions { 28.0 } else { 0_f64 },
    )
}

/// The "New Column" row, which is empty where the table has no expressions.
fn add_expression_row(selector: &Selector) -> View {
    let lists = selector.lists.clone();
    let on_open_expr_panel = selector.on_open_expr_panel.clone();
    let selected_column = selector.selected_column.clone();
    html! {
        if lists.get().has_expressions {
            <AddExpressionButton
                on_open_expr_panel={on_open_expr_panel.clone()}
                selected_column={selected_column.clone()}
            />
        } else {
            <span />
        }
    }
}

/// A `ColumnSelector` controls the `columns` field of the `ViewConfig`,
/// deriving its options from the table columns and `ViewConfig` expressions.
#[component]
pub fn ColumnSelector(
    engines: Dyn<Engines>,
    presentation: Presentation,
    workspace: Workspace,
    selected_column: Dyn<Option<ColumnLocator>>,
    on_open_expr_panel: Rc<dyn Fn(OpenColumnSettings)>,
    on_resize: Rc<PubSub<()>>,
    auto_width: Dyn<f64>,
    on_auto_width: Rc<dyn Fn(f64)>,
    on_dimensions_reset: Rc<PubSub<()>>,
) -> View {
    let scope = Scope::current();
    let resized: Rc<PubSub<()>> = Default::default();
    let (drag, link) = reducer(&scope, Value(Drag::read(&presentation)), {
        let engines = engines.clone();
        let presentation = presentation.clone();
        let resized = resized.clone();
        move |drag: &Value<Drag>, msg, link: &Dispatch<ColumnSelectorMsg>| {
            let Engines { session, renderer } = untracked(|| engines.get());
            let props = ColumnSelectorProps {
                session,
                renderer,
                presentation: presentation.clone(),
            };

            let is_hover = matches!(msg, HoverActiveIndex(_));
            if !update(&props, msg) {
                drag.clone()
            } else if is_hover {
                later(link, Redraw);
                drag.clone()
            } else {
                let resized = resized.clone();
                after_commit(move || resized.emit(()));
                Value(Drag::read(&presentation))
            }
        }
    });

    let drop_sub = presentation.drop_received.add_listener({
        let link = link.clone();
        move |x| link.send(ColumnSelectorMsg::Drop(x))
    });

    let column_dropdown = ColumnDropDownElement::new(untracked(|| engines.get().session));
    let on_reset: Rc<PubSub<()>> = Default::default();
    let reset_sub = on_dimensions_reset.add_listener({
        let on_reset = on_reset.clone();
        move |()| on_reset.emit(())
    });

    let resize_sub = on_resize.add_listener({
        let resized = resized.clone();
        move |()| resized.emit(())
    });

    scope.on_cleanup(move || drop((drop_sub, reset_sub, resize_sub)));
    scope.effect({
        let engines = engines.clone();
        let presentation = presentation.clone();
        let link = link.clone();
        move || {
            let Engines { session, renderer } = engines.get();
            session.store().has_table();
            session.store().config();
            session.store().metadata();
            renderer.store().config();
            renderer.store().columns_config();
            presentation.dragdrop().column();
            let link = link.clone();
            after_commit(move || link.send(StoreChanged));
        }
    });

    scope.effect({
        let auto_width = auto_width.clone();
        let resized = resized.clone();
        move || {
            auto_width.get();
            let resized = resized.clone();
            after_commit(move || resized.emit(()));
        }
    });

    let lists = scope.memo({
        let engines = engines.clone();
        let selected_column = selected_column.clone();
        move || Rc::new(lists(&engines.get(), &selected_column.get(), &drag.value()))
    });

    let selector = Selector {
        engines,
        presentation: presentation.clone(),
        workspace,
        selected_column,
        on_open_expr_panel,
        column_dropdown: column_dropdown.clone(),
        lists: lists.clone(),
        link,
    };

    let active_items = {
        let lists = lists.clone();
        move || {
            let lists = lists.get();
            let mut items = vec![
                item("derived_control", 0_f64),
                item("config_selector", lists.config_size_hint),
            ];

            items.extend(lists.active.iter().map(|x| item(&x.key, x.size_hint)));
            if lists.inactive.is_empty() {
                items.push(add_expression_item(&lists));
            }

            Rc::new(items)
        }
    };

    let inactive_items = {
        let lists = lists.clone();
        move || {
            let lists = lists.get();
            let mut items = vec![
                item("__add_all_columns__", 0_f64),
                add_expression_item(&lists),
            ];

            items.extend(lists.inactive.iter().map(|x| item(&x.name, 28.0)));
            Rc::new(items)
        }
    };

    let active_row: Rc<dyn Fn(String) -> View> = Rc::new({
        let selector = selector.clone();
        move |key: String| match key.as_str() {
            "derived_control" => html! {
                <DerivedControl
                    engines={selector.engines.clone()}
                    presentation={selector.presentation.clone()}
                    workspace={selector.workspace.clone()}
                />
            },
            "config_selector" => html! { <ConfigSelector selector={selector.clone()} /> },
            "__add_expression__" => add_expression_row(&selector),
            _ => html! { <ActiveColumn id={key.clone()} selector={selector.clone()} /> },
        }
    });

    let inactive_row: Rc<dyn Fn(String) -> View> = Rc::new({
        let selector = selector.clone();
        move |key: String| match key.as_str() {
            "__add_all_columns__" => {
                let link = selector.link.clone();
                html! {
                    <span
                        id="add-all-columns"
                        onmousedown={primary(move || link.send(AddAllColumns))}
                    />
                }
            },
            "__add_expression__" => add_expression_row(&selector),
            _ => html! { <InactiveColumn id={key.clone()} selector={selector.clone()} /> },
        }
    });

    let zone = NodeRef::default();
    let dragenter: Rc<dyn Fn(DragEvent)> = Rc::new(drag_enter(&zone, || {}));
    let dragleave: Rc<dyn Fn(DragEvent)> = Rc::new(drag_leave(&zone, {
        move || selector.link.send(HoverActiveIndex(None))
    }));

    let dragover: Rc<dyn Fn(DragEvent)> = Rc::new({
        let presentation = presentation.clone();
        move |event: DragEvent| presentation.notify_drag_over(&event)
    });

    let ondrop: Rc<dyn Fn(DragEvent)> = Rc::new({
        let presentation = presentation.clone();
        move |event: DragEvent| presentation.notify_drop(&event)
    });

    let active_classes = Dyn::new({
        let lists = lists.clone();
        move || {
            let mut class = "scrollable".to_owned();
            if presentation.dragdrop().column().is_some() {
                class.push_str(" dragdrop-highlight");
            }

            if lists.get().is_aggregated {
                class.push_str(" is-aggregated");
            }

            class
        }
    });

    let initial_width = untracked(|| auto_width.get());
    let active_pane: Rc<dyn Fn() -> View> = Rc::new({
        let on_reset = on_reset.clone();
        let resized = resized.clone();
        move || {
            html! {
                <div id="selected-columns">
                    <ScrollPanel
                        id="active-columns"
                        omit_autosize_div={true}
                        class={active_classes.clone()}
                        dragover={Some(dragover.clone())}
                        dragenter={Some(dragenter.clone())}
                        dragleave={Some(dragleave.clone())}
                        viewport_ref={zone.clone()}
                        initial_width={initial_width}
                        on_auto_width={on_auto_width.clone()}
                        ondrop={Some(ondrop.clone())}
                        on_resize={resized.clone()}
                        on_dimensions_reset={on_reset.clone()}
                        items={active_items.clone()}
                        row={active_row.clone()}
                    />
                </div>
            }
        }
    });

    let inactive_pane: Rc<dyn Fn() -> View> = Rc::new({
        let on_reset = on_reset.clone();
        let resized = resized.clone();
        move || {
            html! {
                <ScrollPanel
                    id="sub-columns"
                    class={|| "scrollable".to_owned()}
                    on_resize={resized.clone()}
                    on_dimensions_reset={on_reset.clone()}
                    items={inactive_items.clone()}
                    row={inactive_row.clone()}
                />
            }
        }
    });

    let split_reset: Rc<dyn Fn()> = Rc::new({
        let resized = resized.clone();
        move || {
            on_reset.emit(());
            resized.emit(());
        }
    });

    let split_resize: Rc<dyn Fn(i32, i32)> = Rc::new(move |_, _| {
        let resized = resized.clone();
        after_commit(move || resized.emit(()));
    });

    let keep: Rc<RefCell<Option<String>>> = Rc::default();
    let has_inactive = scope.memo(move || !lists.get().inactive.is_empty());
    let single = active_pane.clone();
    html! {
        if has_inactive.get() {
            <SplitPanes
                orientation={Orientation::Vertical}
                on_reset={split_reset.clone()}
                on_resize={split_resize.clone()}
                keep={keep.clone()}
                first={active_pane.clone()}
                second={inactive_pane.clone()}
            />
        } else {
            {..single()}
        }
        <ColumnDropDownPortal element={column_dropdown} />
    }
}
