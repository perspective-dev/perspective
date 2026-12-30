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

//! The parts of a column row: its type icon, buttons, and the empty and
//! invalid slots of a list.

use std::collections::HashSet;
use std::rc::Rc;

use perspective_ui::{Dyn, NodeRef, Scope, State, View, after_commit, component, html, untracked};
use web_sys::{DragEvent, FocusEvent, HtmlInputElement, InputEvent, KeyboardEvent, MouseEvent};

use super::column_dropdown::{ColumnDropDownElement, InPlaceColumn};
use super::type_icon::TypeIconType;
use crate::components::style::StyleSurface;
use crate::presentation::{
    ColumnSettingsTab, ColumnSettingsTarget, OpenColumnSettings, Presentation,
};
use crate::session::SessionMetadataRc;
use crate::ui::modal::Modal;
use crate::utils::*;

#[component]
pub fn TypeIcon(ty: Dyn<String>) -> View {
    html! { <span class={format!("{} type-icon", ty.get())} /> }
}

/// The class name a column type is shown with.
pub fn icon_name(ty: impl Into<TypeIconType>) -> String {
    ty.into().to_string()
}

/// A mouse handler which acts on the primary button only.
pub fn primary(f: impl Fn() + 'static) -> impl Fn(MouseEvent) + 'static {
    move |event: MouseEvent| {
        if event.button() == 0 {
            f();
        }
    }
}

/// A button that opens a column's settings, with an info button before it
/// where the column has metadata.
#[component]
pub fn ExprEditButton(
    name: String,
    on_open: Rc<dyn Fn(OpenColumnSettings)>,
    is_editing: Dyn<bool>,
    is_disabled: Dyn<bool>,
    has_info: Dyn<bool>,
) -> View {
    let open = {
        let name = name.clone();
        let on_open = on_open.clone();
        Rc::new(move || on_open(ColumnSettingsTarget::Column(name.clone()).into()))
    };

    let info: Rc<dyn Fn()> = Rc::new(move || {
        on_open(OpenColumnSettings {
            target: Some(ColumnSettingsTarget::Column(name.clone())),
            tab: Some(ColumnSettingsTab::Info),
        })
    });

    let shown = has_info.clone();
    html! {
        if has_info.get() {
            <span
                onmousedown={
                    let info = info.clone();
                    primary(move || info())
                }
                class="column-info-indicator"
            />
        }
        <span
            onmousedown={
                let open = open.clone();
                primary(move || open())
            }
            class={
                let mut class = "expression-edit-button".to_owned();
                if is_disabled.get() {
                    class.push_str(" disabled");
                } else if is_editing.get() {
                    class.push_str(" is-editing");
                }

                if shown.get() {
                    class.push_str(" has-info");
                }

                class
            }
        >
            <span class="icon" />
        </span>
    }
}

pub fn drag_start(
    presentation: &Presentation,
    column: String,
    action: DragTarget,
) -> impl Fn(DragEvent) + 'static {
    let presentation = presentation.clone();
    move |event: DragEvent| {
        if presentation.set_drag_image(&event) {
            presentation.notify_drag_start(column.clone(), DragEffect::from_drag(&event, action))
        }
    }
}

pub fn drag_end(presentation: &Presentation) -> impl Fn(DragEvent) + 'static {
    let presentation = presentation.clone();
    move |_: DragEvent| presentation.notify_drag_end()
}

/// The draggable row of a `column-selector-column`.
#[component]
pub fn ColumnRow(
    name: String,
    col_type: Dyn<String>,
    aggregate: Option<Rc<dyn Fn() -> View>>,

    trailing: Option<Rc<dyn Fn() -> View>>,
    wrapper_class: Option<Dyn<String>>,
    wrapper_ref: Option<NodeRef>,
    on_drag_start: Option<Rc<dyn Fn(DragEvent)>>,
    on_drag_end: Option<Rc<dyn Fn(DragEvent)>>,
) -> View {
    let wrapper_class = wrapper_class.unwrap_or_default();
    let wrapper_ref = wrapper_ref.unwrap_or_default();

    let draggable = on_drag_start.is_some().then_some("true");
    let has_aggregate = aggregate.is_some();
    let class = move || {
        let mut class = "column-selector-draggable".to_owned();
        if has_aggregate {
            class.push_str(" show-aggregate");
        }

        let extra = wrapper_class.get();
        if !extra.is_empty() {
            class.push(' ');
            class.push_str(&extra);
        }

        class
    };

    let spacer = !has_aggregate;
    let aggregate = aggregate.map(|x| x());
    let trailing = trailing.map(|x| x());
    let start = move |event: DragEvent| {
        if let Some(f) = &on_drag_start {
            f(event)
        }
    };

    let end = move |event: DragEvent| {
        if let Some(f) = &on_drag_end {
            f(event)
        }
    };

    html! {
        <div
            ref={wrapper_ref}
            draggable={draggable}
            ondragstart={start}
            ondragend={end}
            class={class()}
        >
            <div class="column-selector-column-border">
                <span class="drag-handle icon" />
                <TypeIcon ty={col_type} />
                {..aggregate}
                <span class="column_name">{ name.clone() }</span>
                if spacer {
                    <span class="column-selector--spacer" />
                }
                {..trailing}
            </div>
        </div>
    }
}

/// A column of `group_by`, `split_by` or a window's partition.
#[component]
pub fn PivotColumn(
    column: String,
    action: DragTarget,
    presentation: Presentation,
    metadata: Dyn<SessionMetadataRc>,
    on_open: Option<Rc<dyn Fn(OpenColumnSettings)>>,
    is_editing: Option<Dyn<bool>>,
) -> View {
    let is_editing = is_editing.unwrap_or_default();

    let ty = {
        let metadata = metadata.clone();
        let column = column.clone();
        move || {
            icon_name(
                metadata
                    .get()
                    .get_column_table_type(&column)
                    .unwrap_or(perspective_client::config::ColumnType::Integer),
            )
        }
    };

    let edit = on_open.map(|on_open| {
        let name = column.clone();
        let column = column.clone();
        let is_editing = is_editing.clone();
        let metadata = metadata.clone();
        html! {
            <ExprEditButton
                name={name}
                on_open={on_open.clone()}
                is_editing={is_editing}
                is_disabled={|| false}
                has_info={move || metadata.get().get_column_metadata(&column).is_some()}
            />
        }
    });

    html! {
        <div
            draggable="true"
            ondragstart={drag_start(&presentation, column.clone(), action)}
            ondragend={drag_end(&presentation)}
            class="pivot-column-draggable"
        >
            <div class="pivot-column-border">
                <span class="drag-handle icon" />
                <TypeIcon ty={ty} />
                <span class="column_name">{ column.clone() }</span>
                {..edit}
            </div>
        </div>
    }
}

/// The empty slot of a list, an input which completes column names.
#[component]
pub fn EmptyColumn(
    column_dropdown: ColumnDropDownElement,
    exclude: Dyn<HashSet<String>>,
    on_select: Rc<dyn Fn(InPlaceColumn)>,
) -> View {
    let scope = Scope::current();

    let input = NodeRef::default();
    let callback = Callback::from(move |x| on_select(x));
    scope.on_cleanup({
        let column_dropdown = column_dropdown.clone();
        move || {
            let _ = column_dropdown.hide();
        }
    });

    let on_blur = {
        let column_dropdown = column_dropdown.clone();
        let input = input.clone();
        move |_: FocusEvent| {
            let _ = column_dropdown.hide();
            if let Some(elem) = input.cast::<HtmlInputElement>() {
                elem.set_value("");
            }
        }
    };

    let on_keydown = {
        let column_dropdown = column_dropdown.clone();
        move |event: KeyboardEvent| match event.key_code() {
            40 => column_dropdown.item_down(),
            38 => column_dropdown.item_up(),
            13 => {
                column_dropdown.item_select();
                let _ = column_dropdown.hide();
            },
            _ => {},
        }
    };

    let on_input = {
        let input = input.clone();
        let exclude = exclude.clone();
        move |_: InputEvent| {
            if let Some(elem) = input.cast::<HtmlInputElement>() {
                column_dropdown.autocomplete(elem, untracked(|| exclude.get()), callback.clone());
            }
        }
    };

    let view = {
        let input = input.clone();
        html! {
            <div class="pivot-column column-empty">
                <input
                    spellcheck="false"
                    ref={input}
                    onblur={on_blur}
                    onkeydown={on_keydown}
                    oninput={on_input}
                    class="column-empty-input"
                />
            </div>
        }
    };

    scope.effect(move || {
        exclude.get();
        let input = input.clone();
        after_commit(move || {
            if let Some(elem) = input.cast::<HtmlInputElement>() {
                let _ = elem.blur();
            }
        });
    });

    view
}

#[component]
pub fn InvalidColumn() -> View {
    html! {
        <div class="pivot-column column-empty column-invalid">
            <div class="column-invalid-input" />
        </div>
    }
}

#[derive(Clone, PartialEq)]
struct DropDown {
    target: Option<web_sys::HtmlElement>,
    values: Vec<InPlaceColumn>,
    selected: usize,
    width: f64,
}

impl DropDown {
    fn read(element: &ColumnDropDownElement) -> Self {
        let state = element.state.borrow();
        Self {
            target: state.target.clone(),
            values: state.values.clone(),
            selected: state.selected,
            width: state.width,
        }
    }
}

/// The popup of a [`ColumnDropDownElement`].
#[component]
pub fn ColumnDropDownPortal(element: ColumnDropDownElement) -> View {
    let scope = Scope::current();

    let model = scope.state(DropDown::read(&element));
    let sub = element.notify.add_listener({
        let element = element.clone();
        let model = model.clone();
        move |()| model.set(DropDown::read(&element))
    });

    scope.on_cleanup(move || drop(sub));
    let target = model.clone();
    let on_close: Rc<dyn Fn()> = Rc::new({
        let element = element.clone();
        move || {
            let _ = element.hide();
        }
    });

    html! {
        <Modal
            tag="perspective-dropdown"
            sheet={StyleSurface::ColumnDropdown.static_sheet()}
            target={move || target.value().target}
            own_focus={false}
            on_close={on_close.clone()}
        >
            {..drop_down_view(&model, &element)}
        </Modal>
    }
}

fn drop_down_view(model: &State<DropDown>, element: &ColumnDropDownElement) -> View {
    let position = model.clone();
    let count = model.clone();
    let rows = model.clone();
    let element = element.clone();
    html! {
        <style
            prop:textContent={
                let width = position.value().width;
                format!(":host{{min-width:{width}px;max-width:{width}px}}")
            }
        />
        if count.value().values.is_empty() {
            <span class="no-results" />
        } else {
            for index in 0..rows.value().values.len() {
                {..drop_down_row(index, &rows, &element)}
            }
        }
    }
}

fn drop_down_row(index: usize, model: &State<DropDown>, element: &ColumnDropDownElement) -> View {
    let value = {
        let model = model.clone();
        Dyn::new(move || model.value().values.get(index).cloned())
    };

    let shown = value.clone();
    let model = model.clone();
    let element = element.clone();
    html! {
        <span
            onmousedown={
                move |_: MouseEvent| {
                    let on_select = element.state.borrow().on_select.clone();
                    if let (Some(value), Some(on_select)) = (untracked(|| value.get()), on_select) {
                        on_select.emit(value);
                    }
                }
            }
            class={(model.value().selected == index).then_some("selected")}
        >
            match shown.get() {
                Some(InPlaceColumn::Column(column)) => {
                    <span title={column.clone()}>{ column }</span>
                }
                Some(InPlaceColumn::Expression(expression)) => {
                    <span id="add-expression">
                        <span class="icon" />
                        { expression.name.to_string() }
                    </span>
                }
                None => {}
            }
        </span>
    }
}
