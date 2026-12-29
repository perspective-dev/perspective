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

//! The column settings drawer: its split panel, the column's header, and
//! the Attributes, Window, Style and Info tabs.

use std::rc::Rc;

use perspective_client::config::{Expression, WindowSpec};
use perspective_client::utils::PerspectiveResultExt;
use perspective_ui::{
    Dispatch, Dyn, Memo, Scope, State, Value, View, after_commit, component, foreign, html,
    untracked,
};

use super::editable_header::{EditableHeader, Header};
use super::expression_editor::ExpressionEditor;
use super::style_tab::{StyleTab, StyleTarget};
use super::window_editor::WindowEditor;
use crate::components::columns::column_views::icon_name;
use crate::components::columns::type_icon::TypeIconType;
use crate::presentation::{ColumnLocator, ColumnSettingsTab, Presentation};
use crate::queries::{column_settings_tabs, is_pivot_only_column};
use crate::renderer::{Renderer, RendererPropsStore};
use crate::session::{Session, SessionPropsStore};
use crate::tasks::{
    delete_expr, delete_window, save_expr, save_window, update_expr, update_window,
};
use crate::ui::containers::split_panel::SplitPanes;
use crate::ui::form::{SaveSettings, SaveState};
use crate::ui::markdown_fragment;
use crate::ui::reducer::field;
use crate::ui::sidebar::{Sidebar, TabList};
use crate::utils::Callback;
use crate::workspace::Workspace;

#[derive(Clone)]
pub struct ColumnSettingsDrawerProps {
    pub selected_column: ColumnLocator,
    pub selected_tab: Option<ColumnSettingsTab>,
    pub width_override: Option<i32>,
    pub auto_width: f64,
    pub is_pinned: bool,
    pub on_close: Callback<()>,
    pub on_select_tab: Callback<ColumnSettingsTab>,
    pub on_auto_width: Callback<f64>,
    pub on_toggle_pin: Callback<()>,
    pub on_reset: Callback<()>,
    pub on_resize: Callback<(i32, i32)>,
    pub on_resize_finished: Callback<()>,
    pub presentation: Presentation,
    pub renderer: Renderer,
    pub session: Session,
    pub workspace: Workspace,
}

impl PartialEq for ColumnSettingsDrawerProps {
    fn eq(&self, other: &Self) -> bool {
        self.selected_column == other.selected_column
            && self.selected_tab == other.selected_tab
            && self.width_override == other.width_override
            && self.auto_width == other.auto_width
            && self.is_pinned == other.is_pinned
            && self.session == other.session
            && self.renderer == other.renderer
    }
}

/// The active panel's engines.
#[derive(Clone, PartialEq)]
struct Engines {
    session: Session,
    renderer: Renderer,
}

#[derive(Clone)]
struct Drawer {
    selected_column: Dyn<ColumnLocator>,
    selected_tab: Dyn<Option<ColumnSettingsTab>>,
    width_override: Dyn<Option<i32>>,
    auto_width: Dyn<f64>,
    is_pinned: Dyn<bool>,
    engines: Dyn<Engines>,
    presentation: Presentation,
    workspace: Workspace,
    on_close: Rc<dyn Fn()>,
    on_select_tab: Rc<dyn Fn(ColumnSettingsTab)>,
    on_auto_width: Rc<dyn Fn(f64)>,
    on_toggle_pin: Rc<dyn Fn()>,
    on_reset: Rc<dyn Fn()>,
    on_resize: Rc<dyn Fn(i32, i32)>,
    on_resize_finished: Rc<dyn Fn()>,
}

fn action(callback: Callback<()>) -> Rc<dyn Fn()> {
    Rc::new(move || callback.emit(()))
}

/// The column settings drawer, as the root mounts it.
#[component]
pub fn ColumnSettingsDrawer(props: Dyn<ColumnSettingsDrawerProps>) -> View {
    let start = untracked(|| props.get());
    let is_pinned = field(&props, |p| p.is_pinned);
    let drawer = Drawer {
        selected_column: field(&props, |p| p.selected_column),
        selected_tab: field(&props, |p| p.selected_tab),
        width_override: field(&props, |p| p.width_override),
        auto_width: field(&props, |p| p.auto_width),
        is_pinned: is_pinned.clone(),
        engines: field(&props, |p| Engines {
            session: p.session,
            renderer: p.renderer,
        }),
        presentation: start.presentation.clone(),
        workspace: start.workspace.clone(),
        on_close: action(start.on_close.clone()),
        on_select_tab: {
            let callback = start.on_select_tab.clone();
            Rc::new(move |x| callback.emit(x))
        },
        on_auto_width: {
            let callback = start.on_auto_width.clone();
            Rc::new(move |x| callback.emit(x))
        },
        on_toggle_pin: action(start.on_toggle_pin.clone()),
        on_reset: action(start.on_reset.clone()),
        on_resize: {
            let callback = start.on_resize.clone();
            Rc::new(move |x, y| callback.emit((x, y)))
        },
        on_resize_finished: action(start.on_resize_finished),
    };

    let class = move || {
        if is_pinned.get() {
            "split-panel pinned orient-reverse"
        } else {
            "split-panel orient-reverse"
        }
    };

    html! {
        <div id="modal_panel" class={class()}>
            {..build(drawer)}
        </div>
    }
}

fn build(drawer: Drawer) -> View {
    let pane: Rc<dyn Fn() -> View> = Rc::new({
        let drawer = drawer.clone();
        move || html! { <ColumnSettingsPanel drawer={drawer.clone()} /> }
    });

    html! {
        <SplitPanes
            reverse={true}
            deferred={drawer.is_pinned.clone()}
            size={drawer.width_override.clone()}
            on_reset={drawer.on_reset.clone()}
            on_resize={drawer.on_resize.clone()}
            on_resize_finished={drawer.on_resize_finished.clone()}
            first={pane.clone()}
        />
    }
}

/// The values the edited column's forms start from.
#[derive(Clone, PartialEq)]
struct Initials {
    column_name: String,
    expr: Rc<String>,
    header: Option<String>,
    window: Option<WindowSpec>,
}

#[derive(Clone, PartialEq)]
struct Form {
    initials: Initials,
    expr_valid: bool,
    expr_value: Rc<String>,
    header_valid: bool,
    header_value: Option<String>,
    initial_expr_value: Rc<String>,
    initial_header_value: Option<String>,
    initial_window_value: Option<WindowSpec>,
    window_value: Option<WindowSpec>,
    reset_count: u8,
    reset_enabled: bool,
    save_enabled: bool,
}

impl Form {
    fn reset_to(initials: Initials, reset_count: u8, expr_valid: bool) -> Self {
        Self {
            expr_valid,
            expr_value: initials.expr.clone(),
            header_valid: true,
            header_value: initials.header.clone(),
            initial_expr_value: initials.expr.clone(),
            initial_header_value: initials.header.clone(),
            initial_window_value: initials.window.clone(),
            window_value: initials.window.clone(),
            reset_count: reset_count.wrapping_add(1),
            reset_enabled: false,
            save_enabled: false,
            initials,
        }
    }

    fn save_enabled_effect(&mut self) {
        let changed = self.expr_value != self.initial_expr_value
            || self.header_value != self.initial_header_value;
        self.save_enabled = changed && self.expr_valid && self.header_valid;
    }
}

#[derive(Debug)]
pub enum ColumnSettingsPanelMsg {
    /// A store field the form's initial values come from has changed.
    StoreChanged,

    SetExprValue(Rc<String>),
    SetExprValid(bool),
    SetHeaderValue(Option<String>),
    SetHeaderValid(bool),
    SetWindowValue(Option<WindowSpec>),
    SetSelectedTab((usize, ColumnSettingsTab)),
    OnSaveAttributes(()),
    OnResetAttributes(()),
    OnDelete(()),
}

type FormKey = (ColumnLocator, Initials);

/// The column the drawer edits, and the values its forms start from.
fn form_key(drawer: &Drawer) -> FormKey {
    let column = drawer.selected_column.get();
    let session = drawer.engines.get().session;
    let metadata = session.store().metadata();
    let view_config = session.store().config();
    let column_name = metadata.locator_name_or_default(&column);
    let expr = metadata
        .get_expression_by_alias(&column_name)
        .or_else(|| view_config.expressions.get(&column_name).cloned())
        .unwrap_or_default();

    let expr = Rc::new(expr);
    let header = (*expr != column_name).then_some(column_name.clone());
    let window = column
        .name()
        .and_then(|name| view_config.windows.get(name))
        .cloned();

    let initials = Initials {
        column_name,
        expr,
        header,
        window,
    };

    (column, initials)
}

#[derive(Clone)]
struct Panel {
    drawer: Drawer,
    key: Memo<FormKey>,

    /// The form as last written, and the key it was written for.
    form: State<(FormKey, Form)>,
    link: Dispatch<ColumnSettingsPanelMsg>,
}

impl Panel {
    fn session(&self) -> Session {
        self.drawer.engines.get().session
    }

    fn renderer(&self) -> Renderer {
        self.drawer.engines.get().renderer
    }

    fn column(&self) -> ColumnLocator {
        self.drawer.selected_column.get()
    }

    /// The view type of the column.
    fn ty(&self) -> Option<perspective_client::config::ColumnType> {
        let column = self.column();
        let metadata = self.session().store().metadata();
        let view_ty = metadata.locator_view_type(&column);
        match column.name() {
            Some(name) if is_pivot_only_column(name, &self.session().store().config()) => {
                metadata.get_column_table_type(name).or(view_ty)
            },
            _ => view_ty,
        }
    }

    fn tabs(&self) -> Vec<ColumnSettingsTab> {
        self.session().store().column_stats();
        self.renderer().store().plugin_name();
        self.renderer().store().config_defaults();
        self.renderer().store().theme_capture();
        column_settings_tabs(
            &self.column(),
            &self.session().store().config(),
            &self.session().store().metadata(),
            &self.renderer(),
        )
    }

    fn selected_index(&self) -> usize {
        let selected = self.drawer.selected_tab.get();
        self.tabs()
            .iter()
            .position(|tab| Some(*tab) == selected)
            .unwrap_or_default()
    }

    /// The form of the current key, which starts over when the key changes.
    fn form(&self) -> Form {
        let key = self.key.get();
        let (written, form) = self.form.value();
        if written == key {
            form
        } else {
            Form::reset_to(key.1, form.reset_count, form.expr_valid)
        }
    }

    fn callback<T: 'static>(
        &self,
        msg: impl Fn(T) -> ColumnSettingsPanelMsg + 'static,
    ) -> Rc<dyn Fn(T)> {
        let link = self.link.clone();
        Rc::new(move |x| link.send(msg(x)))
    }

    fn action(&self, msg: fn(()) -> ColumnSettingsPanelMsg) -> Rc<dyn Fn()> {
        let link = self.link.clone();
        Rc::new(move || link.send(msg(())))
    }

    fn is_window_tab(&self) -> bool {
        matches!(
            self.drawer.selected_tab.get(),
            Some(ColumnSettingsTab::Window)
        )
    }

    fn header(&self) -> Header {
        let form = self.form();
        let column = self.column();
        let tab = self.drawer.selected_tab.get();
        let is_window_tab = self.is_window_tab();
        Header {
            icon_type: self
                .ty()
                .map_or_else(|| icon_name(TypeIconType::Expr), icon_name),
            editable: (column.is_expr() && matches!(tab, Some(ColumnSettingsTab::Attributes)))
                || (column.is_window_editable() && is_window_tab),
            value: form.header_value,
            initial_value: form.initial_header_value,
            placeholder: if is_window_tab {
                Rc::new(form.initials.column_name)
            } else {
                form.expr_value
            },
            metadata: self.session().store().metadata(),
        }
    }

    fn disable_delete(&self) -> bool {
        let config = self.session().store().config();
        self.column().name().is_some_and(|name| {
            config
                .columns
                .iter()
                .any(|x| x.as_ref().is_some_and(|x| x == name))
                || config.group_by.iter().any(|x| x == name)
                || config.split_by.iter().any(|x| x == name)
                || config.filter.iter().any(|x| x.column() == name)
                || config.sort.iter().any(|x| &x.0 == name)
        })
    }

    fn save_state(&self, window: bool) -> SaveState {
        let form = self.form();
        let column = self.column();
        let changed = form.window_value != form.initial_window_value
            || form.header_value != form.initial_header_value;

        SaveState {
            save_enabled: if window {
                form.window_value.is_some() && changed && form.header_valid
            } else {
                form.save_enabled
            },
            reset_enabled: form.reset_enabled,
            is_save: column.name().is_some(),
            show_danger_zone: if window {
                column.is_saved_window()
            } else {
                column.is_saved_expr()
            },
            disable_delete: self.disable_delete(),
        }
    }
}

fn save_window_spec(drawer: &Drawer, form: &mut Form) {
    let Some(spec) = form.window_value.clone() else {
        return;
    };

    let name = form
        .header_value
        .clone()
        .unwrap_or_else(|| form.initials.column_name.clone());

    let Engines { session, renderer } = drawer.engines.get();
    match &drawer.selected_column.get() {
        ColumnLocator::Window(old_name) => update_window(
            &session,
            &renderer,
            &drawer.presentation,
            old_name.clone(),
            name,
            spec.clone(),
        ),
        _ => {
            if let Err(err) = save_window(
                &session,
                &renderer,
                &drawer.presentation,
                name,
                spec.clone(),
            ) {
                tracing::warn!("{}", err);
            }
        },
    }

    form.initial_window_value = Some(spec);
    form.initial_header_value.clone_from(&form.header_value);
    form.save_enabled = false;
    form.reset_enabled = false;
}

fn save_expression(drawer: &Drawer, form: &mut Form) {
    let new_expr = Expression::new(
        form.header_value.clone().map(|s| s.into()),
        (*(form.expr_value)).clone().into(),
    );

    let Engines { session, renderer } = drawer.engines.get();
    match &drawer.selected_column.get() {
        ColumnLocator::Table(_) | ColumnLocator::Window(_) => {
            tracing::error!("Tried to save non-expression column!")
        },
        ColumnLocator::Expression(name) => update_expr(
            &session,
            &renderer,
            &drawer.presentation,
            name.clone(),
            new_expr,
        ),
        ColumnLocator::NewExpression => {
            if let Err(err) = save_expr(&session, &renderer, &drawer.presentation, new_expr) {
                tracing::warn!("{}", err);
            }
        },
    }

    form.initial_expr_value.clone_from(&form.expr_value);
    form.initial_header_value.clone_from(&form.header_value);
    form.save_enabled = false;
    form.reset_enabled = false;
}

/// The form after `msg`.
fn update(drawer: &Drawer, mut form: Form, msg: ColumnSettingsPanelMsg) -> Form {
    match msg {
        ColumnSettingsPanelMsg::StoreChanged => {},
        ColumnSettingsPanelMsg::SetExprValue(val) => {
            if form.expr_value != val {
                form.expr_value = val;
                form.reset_enabled = true;
            }
        },
        ColumnSettingsPanelMsg::SetExprValid(val) => {
            form.expr_valid = val;
            form.save_enabled_effect();
        },
        ColumnSettingsPanelMsg::SetHeaderValue(val) => {
            if form.header_value != val {
                form.header_value = val;
                form.reset_enabled = true;
            }
        },
        ColumnSettingsPanelMsg::SetHeaderValid(val) => {
            form.header_valid = val;
            form.save_enabled_effect();
        },
        ColumnSettingsPanelMsg::SetWindowValue(val) => {
            if form.window_value != val {
                form.window_value = val;
                form.reset_enabled = true;
            }
        },
        ColumnSettingsPanelMsg::SetSelectedTab((_, val)) => (drawer.on_select_tab)(val),
        ColumnSettingsPanelMsg::OnResetAttributes(()) => {
            form.header_value.clone_from(&form.initial_header_value);
            form.expr_value.clone_from(&form.initial_expr_value);
            form.window_value.clone_from(&form.initial_window_value);
            form.save_enabled = false;
            form.reset_enabled = false;
            form.reset_count = form.reset_count.wrapping_add(1);
        },
        ColumnSettingsPanelMsg::OnSaveAttributes(()) => {
            if matches!(drawer.selected_tab.get(), Some(ColumnSettingsTab::Window)) {
                save_window_spec(drawer, &mut form);
            } else {
                save_expression(drawer, &mut form);
            }
        },
        ColumnSettingsPanelMsg::OnDelete(()) => {
            let column = drawer.selected_column.get();
            let Engines { session, renderer } = drawer.engines.get();
            let name = &form.initials.column_name;
            if column.is_saved_expr() {
                delete_expr(&session, &renderer, name).unwrap_or_log();
            } else if column.is_saved_window() {
                delete_window(&session, &renderer, name).unwrap_or_log();
            }

            (drawer.on_close)();
        },
    }

    form
}

#[component]
fn ColumnSettingsPanel(drawer: Drawer) -> View {
    let scope = Scope::current();

    let key = scope.memo({
        let drawer = drawer.clone();
        move || form_key(&drawer)
    });

    let start = untracked(|| key.get());
    let form = Form::reset_to(start.1.clone(), 0, false);
    let (form, link) = scope.reducer(Value((start, form)), {
        let drawer = drawer.clone();
        let key = key.clone();
        move |model: &Value<(FormKey, Form)>, msg, _| {
            let key = untracked(|| key.get());
            let (written, form) = &model.0;
            let form = if *written == key {
                form.clone()
            } else {
                Form::reset_to(key.1.clone(), form.reset_count, form.expr_valid)
            };

            Value((key, untracked(|| update(&drawer, form, msg))))
        }
    });

    let panel = Panel {
        drawer: drawer.clone(),
        key,
        form,
        link,
    };

    scope.effect({
        let panel = panel.clone();
        move || {
            if panel.form.value().0 != panel.key.get() {
                let link = panel.link.clone();
                after_commit(move || link.send(ColumnSettingsPanelMsg::StoreChanged));
            }
        }
    });

    let header: Rc<dyn Fn() -> View> = Rc::new({
        let panel = panel.clone();
        move || {
            let shown = panel.clone();
            let change = panel.clone();
            html! {
                <EditableHeader
                    header={move || shown.header()}
                    on_change={
                        Rc::new(move |value: Option<String>, valid: bool| {
                            change
                                .link
                                .send(ColumnSettingsPanelMsg::SetHeaderValue(value));

                            change
                                .link
                                .send(ColumnSettingsPanelMsg::SetHeaderValid(valid));
                        }) as Rc<dyn Fn(Option<String>, bool)>
                    }
                />
            }
        }
    });

    let tabs = panel.clone();
    let selected = panel.clone();
    let select = panel.clone();
    let body = panel;
    html! {
        <Sidebar
            id_prefix="column_settings"
            on_close={drawer.on_close.clone()}
            width_override={drawer.width_override.clone()}
            auto_width={drawer.auto_width.clone()}
            on_auto_width={drawer.on_auto_width.clone()}
            is_pinned={drawer.is_pinned.clone()}
            on_toggle_pin={drawer.on_toggle_pin.clone()}
            header={header.clone()}
        >
            <TabList
                tabs={
                    let tabs = tabs.clone();
                    move || tabs.tabs().iter().map(ToString::to_string).collect::<Vec<_>>()
                }
                selected={
                    let selected = selected.clone();
                    move || selected.selected_index()
                }
                on_select={
                    let select = select.clone();
                    Rc::new(move |index: usize| {
                        if let Some(tab) = untracked(|| select.tabs().get(index).copied()) {
                            select
                                .link
                                .send(ColumnSettingsPanelMsg::SetSelectedTab((index, tab)));
                        }
                    }) as Rc<dyn Fn(usize)>
                }
            >
                match body.tabs().get(body.selected_index()).copied() {
                    Some(ColumnSettingsTab::Attributes) => {
                        {..attributes_tab(&body)}
                    }
                    Some(ColumnSettingsTab::Window) => {
                        {..window_tab(&body)}
                    }
                    Some(ColumnSettingsTab::Style) => {
                        {..style_tab(&body)}
                    }
                    Some(ColumnSettingsTab::Info) => {
                        {..info_tab(&body)}
                    }
                    None => {}
                }
            </TabList>
        </Sidebar>
    }
}

fn save_section(panel: &Panel, window: bool) -> View {
    let state = panel.clone();
    let on_reset = panel.action(ColumnSettingsPanelMsg::OnResetAttributes);
    let on_save = panel.action(ColumnSettingsPanelMsg::OnSaveAttributes);
    let on_delete = panel.action(ColumnSettingsPanelMsg::OnDelete);
    html! {
        <SaveSettings
            state={move || state.save_state(window)}
            on_reset={on_reset.clone()}
            on_save={on_save.clone()}
            on_delete={on_delete.clone()}
        />
    }
}

fn attributes_tab(panel: &Panel) -> View {
    let input = panel.clone();
    let validate = panel.clone();
    let alias = panel.clone();
    let disabled = panel.clone();
    let initial = panel.clone();
    let reset = panel.clone();
    let on_save = panel.action(ColumnSettingsPanelMsg::OnSaveAttributes);
    let save = save_section(panel, false);
    let session = {
        let panel = panel.clone();
        Dyn::new(move || panel.session())
    };
    html! {
        <div id="attributes-tab">
            <div id="attributes-expr" class="tab-section">
                <ExpressionEditor
                    on_input={input.callback(ColumnSettingsPanelMsg::SetExprValue)}
                    on_save={on_save.clone()}
                    on_validate={validate.callback(ColumnSettingsPanelMsg::SetExprValid)}
                    alias={move || alias.column().name().cloned()}
                    initial_expr={move || initial.form().initial_expr_value}
                    disabled={move || !disabled.column().is_expr()}
                    reset_count={move || reset.form().reset_count}
                    session={session}
                />
            </div>
            <div class="tab-section">{..save}</div>
        </div>
    }
}

fn window_tab(panel: &Panel) -> View {
    let initial = panel.clone();
    let reset = panel.clone();
    let change = panel.clone();
    let save = save_section(panel, true);
    let presentation = panel.drawer.presentation.clone();
    let session = {
        let panel = panel.clone();
        Dyn::new(move || panel.session())
    };
    html! {
        <div id="window-tab">
            <div id="window-editor-section" class="tab-section">
                <WindowEditor
                    initial={move || initial.form().initial_window_value}
                    on_change={change.callback(ColumnSettingsPanelMsg::SetWindowValue)}
                    reset_count={move || reset.form().reset_count}
                    presentation={presentation}
                    session={session}
                />
            </div>
            <div class="tab-section">{..save}</div>
        </div>
    }
}

fn style_tab(panel: &Panel) -> View {
    let target = panel.clone();
    let presentation = panel.drawer.presentation.clone();
    let renderer = {
        let panel = panel.clone();
        Dyn::new(move || panel.renderer())
    };
    let session = {
        let panel = panel.clone();
        Dyn::new(move || panel.session())
    };
    let workspace = panel.drawer.workspace.clone();
    html! {
        <StyleTab
            target={
                move || StyleTarget {
                    ty: target.ty(),
                    column_name: target.form().initials.column_name,
                    group_by_depth: target.session().store().config().group_by.len() as u32,
                }
            }
            presentation={presentation}
            renderer={renderer}
            session={session}
            workspace={workspace}
        />
    }
}

/// The column settings tab which shows a table column's metadata.
fn info_tab(panel: &Panel) -> View {
    let panel = panel.clone();
    let description = Dyn::new(move || {
        let name = panel.form().initials.column_name;
        panel
            .session()
            .store()
            .metadata()
            .get_column_metadata(&name)
            .and_then(|x| x.description.as_deref())
            .unwrap_or_default()
            .to_owned()
    });

    html! {
        <div id="info-tab">
            <div class="tab-section column-description">
                match description.get() {
                    text => {
                        {..foreign(&markdown_fragment(&text))}
                    }
                }
            </div>
        </div>
    }
}
