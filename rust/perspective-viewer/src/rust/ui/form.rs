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

//! Form controls of the settings and column drawers.

pub mod intl_label;
pub mod mirrored_textarea;
pub mod multi_stop_gradient_selector;
pub mod palette_selector;

use std::fmt::Display;
use std::rc::Rc;

use perspective_ui::{
    Children, Dyn, NodeRef, Scope, Value, View, after_commit, component, html, untracked,
};
use strum::IntoEnumIterator;
use wasm_bindgen::JsCast;
use web_sys::{Event, HtmlInputElement, HtmlSelectElement, InputEvent, KeyboardEvent, MouseEvent};

use crate::ui::widgets::IntlLabel;
use crate::utils::{Callback, CssKind, NamedValue, left_click};

#[derive(Clone, PartialEq)]
pub enum SelectEntry {
    Option(String),
    Group(String, Vec<String>),
}

impl SelectEntry {
    fn len(&self) -> usize {
        match self {
            Self::Option(_) => 1,
            Self::Group(_, x) => x.len(),
        }
    }

    fn key(&self) -> (bool, String) {
        match self {
            Self::Option(x) => (false, x.clone()),
            Self::Group(x, _) => (true, x.clone()),
        }
    }
}

/// The value of option `count` and its place among all options, as
/// `selectedIndex` counts them.
fn find_nth(entries: &[SelectEntry], mut count: i32) -> Option<(usize, String)> {
    let mut before = 0;
    for entry in entries {
        match entry {
            SelectEntry::Option(_) if count > 0 => count -= 1,
            SelectEntry::Group(_, x) if count >= x.len() as i32 => count -= x.len() as i32,
            SelectEntry::Group(_, x) => {
                let value = x.get(count as usize)?;
                return Some((before + count as usize, value.clone()));
            },
            SelectEntry::Option(x) => return Some((before, x.clone())),
        }

        before += entry.len();
    }

    None
}

pub enum SelectMsg {
    SelectedChanged(i32),
    KeyboardInput(bool, i32, String),

    /// The selected value given by the owner changed.
    Selected(String),
}

fn option_view(value: String, label: String, selected: Dyn<String>) -> View {
    html! {
        <option
            value={value.clone()}
            selected={(selected.get() == value).then_some("selected")}
        >
            { label.clone() }
        </option>
    }
}

/// A `<select>` of `entries`, whose values are their labels.
#[component]
pub fn Select(
    entries: Dyn<Rc<Vec<SelectEntry>>>,
    selected: Dyn<String>,
    on_select: Rc<dyn Fn(usize)>,
    is_autosize: Option<bool>,
    label: Option<Dyn<Option<String>>>,
    id: Option<&'static str>,
    class: Option<&'static str>,
    wrapper_class: Option<&'static str>,
) -> View {
    let is_autosize = is_autosize.unwrap_or_default();
    let label = label.unwrap_or_default();
    let class = class.unwrap_or_default();
    let wrapper_class = wrapper_class.unwrap_or_default();

    let scope = Scope::current();

    let elem = NodeRef::default();
    let (shown, link) = scope.reducer(Value(untracked(|| selected.get())), {
        let entries = entries.clone();
        move |shown: &Value<String>, msg, _| {
            let picked = match msg {
                SelectMsg::Selected(value) => return Value(value),
                SelectMsg::SelectedChanged(x) => untracked(|| find_nth(&entries.get(), x)),
                SelectMsg::KeyboardInput(true, index, code) => match code.as_str() {
                    "ArrowUp" => untracked(|| find_nth(&entries.get(), index - 1)),
                    "ArrowDown" => untracked(|| find_nth(&entries.get(), index + 1)),
                    _ => None,
                },
                SelectMsg::KeyboardInput(false, ..) => None,
            };

            match picked {
                Some((index, value)) => {
                    on_select(index);
                    Value(value)
                },
                None => shown.clone(),
            }
        }
    });

    let class = if class.is_empty() {
        "noselect".to_owned()
    } else {
        format!("noselect {class}")
    };

    let wrapper_class = if wrapper_class.is_empty() {
        "dropdown-width-container".to_owned()
    } else {
        format!("dropdown-width-container {wrapper_class}")
    };

    let missing = Dyn::new({
        let entries = entries.clone();
        let selected = selected.clone();
        move || {
            let selected = selected.get();
            !entries
                .get()
                .iter()
                .any(|x| matches!(x, SelectEntry::Option(y) if *y == selected))
        }
    });

    let view = {
        let elem = elem.clone();
        let entries = entries.clone();
        let selected = selected.clone();
        html! {
            if label.get().is_some() && missing.get() {
                <label>{ label.get().unwrap_or_default() }</label>
            }
            <div
                data-value={is_autosize.then(|| shown.value())}
                class={wrapper_class.clone()}
            >
                <select
                    id={id}
                    ref={elem}
                    oninput={
                        let link = link.clone();
                        move |event: InputEvent| {
                            if let Some(x) = event
                                .target()
                                .map(|x| x.unchecked_into::<HtmlSelectElement>())
                            {
                                link.send(SelectMsg::SelectedChanged(x.selected_index()));
                            }
                        }
                    }
                    onkeydown={
                        let link = link.clone();
                        move |event: KeyboardEvent| {
                            event.prevent_default();
                            if let Some(target) = event
                                .target()
                                .map(|x| x.unchecked_into::<HtmlSelectElement>())
                            {
                                link.send(SelectMsg::KeyboardInput(
                                    event.shift_key(),
                                    target.selected_index(),
                                    event.code(),
                                ));
                            }
                        }
                    }
                    class={class.clone()}
                >
                    for (is_group, name) in entries.get().iter().map(SelectEntry::key).collect::<Vec<_>>() {
                        if is_group {
                            <SelectGroup
                                name={name.clone()}
                                entries={entries.clone()}
                                selected={selected.clone()}
                            />
                        } else {
                            {..option_view(name.clone(), name.clone(), selected.clone())}
                        }
                    }
                </select>
                <span class="select-arrow" />
            </div>
        }
    };

    scope.effect(move || {
        let value = selected.get();
        entries.get();
        let link = link.clone();
        let elem = elem.clone();
        after_commit(move || {
            link.send(SelectMsg::Selected(value.clone()));
            if let Some(elem) = elem.cast::<HtmlSelectElement>() {
                elem.set_value(&value);
            }
        });
    });

    view
}

#[component]
fn SelectGroup(name: String, entries: Dyn<Rc<Vec<SelectEntry>>>, selected: Dyn<String>) -> View {
    let group = name.clone();
    let values = move || {
        entries
            .get()
            .iter()
            .find_map(|x| match x {
                SelectEntry::Group(y, values) if *y == group => Some(values.clone()),
                _ => None,
            })
            .unwrap_or_default()
    };

    html! {
        <optgroup label={name.clone()}>
            for value in values() {
                {..option_view(
                    value.clone(),
                    value.strip_prefix(name.as_str()).unwrap_or(&value).trim().to_owned(),
                    selected.clone(),
                )}
            }
        </optgroup>
    }
}

/// A labelled control with a reset button, enabled while `checked`.
#[component]
pub fn OptionalField(
    label: String,
    checked: Dyn<bool>,
    on_check: Rc<dyn Fn()>,
    class: Option<&'static str>,
    children: Option<Children>,
) -> View {
    let class = class.unwrap_or("section");
    let children = children.unwrap_or_default();

    let id = format!("{label}-checkbox");
    let shown = checked.clone();
    html! {
        <IntlLabel name={label} />
        <div
            class={if shown.get() {
                format!("{class} is-default-value")
            } else {
                class.to_owned()
            }}
        >
            {..children}
            if checked.get() {
                <span
                    onclick={
                        let on_check = on_check.clone();
                        move |_: MouseEvent| on_check()
                    }
                    id={id.clone()}
                    class={"reset-default-style"}
                />
            } else {
                <span id={id.clone()} class={"reset-default-style-disabled"} />
            }
        </div>
    }
}

fn number(x: Option<f64>) -> Option<String> {
    x.map(|x| x.to_string())
}

#[component]
pub fn NumberField(
    label: String,
    current: Dyn<Option<f64>>,
    default: Dyn<f64>,
    on_change: Rc<dyn Fn(Option<f64>)>,
    min: Option<Dyn<Option<f64>>>,
    max: Option<Dyn<Option<f64>>>,
    step: Option<Dyn<Option<f64>>>,
) -> View {
    let min = min.unwrap_or_default();
    let max = max.unwrap_or_default();
    let step = step.unwrap_or_default();

    let checked = {
        let current = current.clone();
        let default = default.clone();
        move || current.get().is_some_and(|x| x != default.get())
    };

    let reset: Rc<dyn Fn()> = Rc::new({
        let on_change = on_change.clone();
        move || on_change(None)
    });

    html! {
        <div class="row">
            <OptionalField label={label} on_check={reset.clone()} checked={checked}>
                <input
                    type="number"
                    min={number(min.get())}
                    max={number(max.get())}
                    step={number(step.get())}
                    prop:value={current.get().unwrap_or_else(|| default.get()).to_string()}
                    oninput={
                        let on_change = on_change.clone();
                        move |event: InputEvent| {
                            if let Some(x) = event
                                .target()
                                .map(|x| x.unchecked_into::<HtmlInputElement>())
                            {
                                on_change(Some(x.value_as_number()));
                            }
                        }
                    }
                    class={"parameter"}
                />
            </OptionalField>
        </div>
    }
}

type OnRange = Rc<dyn Fn(Option<(f64, f64)>)>;

#[component]
pub fn NumberRangeField(
    label: String,
    current: Dyn<(f64, f64)>,
    default: Dyn<(f64, f64)>,
    on_change: OnRange,
    min: f64,
    max: f64,
    step: f64,
) -> View {
    let checked = {
        let current = current.clone();
        move || current.get() != default.get()
    };

    let low = NodeRef::default();
    let high = NodeRef::default();
    let reset: Rc<dyn Fn()> = Rc::new({
        let on_change = on_change.clone();
        move || on_change(None)
    });

    let input: Rc<dyn Fn()> = Rc::new({
        let low = low.clone();
        let high = high.clone();
        move || {
            if let Some(low) = low.cast::<HtmlInputElement>()
                && let Some(high) = high.cast::<HtmlInputElement>()
            {
                on_change(Some((low.value_as_number(), high.value_as_number())));
            }
        }
    });

    let upper = current.clone();
    html! {
        <OptionalField label={label} on_check={reset.clone()} checked={checked}>
            <input
                type="number"
                ref={low.clone()}
                min={min.to_string()}
                max={max.to_string()}
                step={step.to_string()}
                prop:value={current.get().0.to_string()}
                oninput={
                    let input = input.clone();
                    move |_: InputEvent| input()
                }
                class={"parameter parameter-min"}
            />
            <input
                type="number"
                ref={high.clone()}
                min={min.to_string()}
                max={max.to_string()}
                step={step.to_string()}
                prop:value={upper.get().1.to_string()}
                oninput={
                    let input = input.clone();
                    move |_: InputEvent| input()
                }
                class={"parameter parameter-max"}
            />
        </OptionalField>
    }
}

/// A row choosing one of `values`, where `default` is the unset value.
pub fn select_value_field<T>(
    label: &'static str,
    values: Dyn<Rc<Vec<T>>>,
    current: Dyn<T>,
    default: Dyn<T>,
    on_change: Rc<dyn Fn(Option<T>)>,
    reset: Dyn<Option<T>>,
) -> View
where
    T: Display + PartialEq + Clone + 'static,
{
    let entries = {
        let values = values.clone();
        move || {
            Rc::new(
                values
                    .get()
                    .iter()
                    .map(|x| SelectEntry::Option(x.to_string()))
                    .collect::<Vec<_>>(),
            )
        }
    };

    let selected = {
        let current = current.clone();
        move || current.get().to_string()
    };

    let on_select: Rc<dyn Fn(usize)> = Rc::new({
        let on_change = on_change.clone();
        move |index| {
            if let Some(x) = untracked(|| values.get().get(index).cloned()) {
                on_change(Some(x));
            }
        }
    });

    let on_check: Rc<dyn Fn()> = Rc::new(move || on_change(untracked(|| reset.get())));
    let checked = move || current.get() != default.get();
    html! {
        <div class="row">
            <OptionalField label={label.to_owned()} on_check={on_check.clone()} checked={checked}>
                <Select
                    entries={entries.clone()}
                    selected={selected.clone()}
                    on_select={on_select.clone()}
                />
            </OptionalField>
        </div>
    }
}

/// A [`select_value_field`] of every variant of `T`, whose reset stores
/// `default`.
pub fn select_enum_field<T>(
    label: &'static str,
    current: Dyn<T>,
    default: Dyn<Option<T>>,
    on_change: Rc<dyn Fn(Option<T>)>,
) -> View
where
    T: IntoEnumIterator + Display + Default + PartialEq + Clone + 'static,
{
    let values = Rc::new(T::iter().collect::<Vec<_>>());
    let unset = default.clone();
    select_value_field(
        label,
        Dyn::constant(values),
        current,
        Dyn::new(move || unset.get().unwrap_or_default()),
        on_change,
        default,
    )
}

fn reset_button(is_modified: Dyn<bool>, on_reset: Rc<dyn Fn()>) -> View {
    html! {
        if is_modified.get() {
            <span
                onclick={
                    let on_reset = on_reset.clone();
                    move |_: MouseEvent| on_reset()
                }
                class="reset-default-style"
            />
        } else {
            <span class="reset-default-style-disabled" />
        }
    }
}

/// The reset button of a color, palette or gradient.
#[component]
pub fn ResetButton(is_modified: Dyn<bool>, on_reset: Rc<dyn Fn()>) -> View {
    reset_button(is_modified, on_reset)
}

#[component]
pub fn ColorSelector(
    color: Dyn<String>,
    on_color: Rc<dyn Fn(String)>,
    on_reset: Rc<dyn Fn()>,
    is_modified: Dyn<bool>,
    label: String,
) -> View {
    html! {
        <IntlLabel name={label} />
        <div class="color-gradient-container">
            <input
                type="color"
                prop:value={color.get()}
                oninput={
                    let on_color = on_color.clone();
                    move |event: InputEvent| {
                        if let Some(x) = event
                            .target()
                            .map(|x| x.unchecked_into::<HtmlInputElement>())
                        {
                            on_color(x.value());
                        }
                    }
                }
                class="parameter"
            />
            <ResetButton is_modified={is_modified} on_reset={on_reset.clone()} />
        </div>
    }
}

const PROMPT: &str = "";

#[component]
pub fn NamedValuePicker(
    kind: CssKind,
    entries: Dyn<Rc<Vec<NamedValue>>>,
    on_select: Rc<dyn Fn(String)>,
    can_pin: Dyn<bool>,
    on_pin: Rc<dyn Fn()>,
) -> View {
    let empty = entries.clone();
    let find = entries;
    html! {
        <div class="named-value-controls">
            if !empty.get().is_empty() {
                <select
                    title="Load a named value"
                    onchange={
                        let on_select = on_select.clone();
                        move |event: Event| {
                            let Some(select) = event
                                .target()
                                .and_then(|x| x.dyn_into::<HtmlSelectElement>().ok())
                            else {
                                return;
                            };

                            let name = select.value();
                            select.set_value(PROMPT);
                            if !name.is_empty() {
                                on_select(name);
                            }
                        }
                    }
                    class="named-value-select"
                >
                    <option value={PROMPT} selected={"selected"} disabled={"disabled"}>"Load"</option>
                    for name in find.get().iter().map(|x| x.name.clone()).collect::<Vec<_>>() {
                        <option value={name.clone()}>{ kind.short_name(&name) }</option>
                    }
                </select>
            }
            if can_pin.get() {
                <span
                    title="Pin this value to the workspace palette"
                    onmousedown={
                        let on_pin = on_pin.clone();
                        move |event: MouseEvent| {
                            event.prevent_default();
                            on_pin();
                        }
                    }
                    class="named-value-pin"
                />
            }
        </div>
    }
}

#[derive(Clone, PartialEq)]
pub struct SaveState {
    pub save_enabled: bool,
    pub reset_enabled: bool,
    pub show_danger_zone: bool,
    pub disable_delete: bool,
    pub is_save: bool,
}

#[component]
pub fn SaveSettings(
    state: Dyn<SaveState>,
    on_reset: Rc<dyn Fn()>,
    on_save: Rc<dyn Fn()>,
    on_delete: Rc<dyn Fn()>,
) -> View {
    let press = |f: &Rc<dyn Fn()>| {
        let f = f.clone();
        let callback = left_click(Callback::from(move |_: MouseEvent| f()));
        move |event: MouseEvent| callback.emit(event)
    };

    let delete = press(&on_delete);
    let reset = press(&on_reset);
    let save = press(&on_save);
    let delete: Rc<dyn Fn(MouseEvent)> = Rc::new(delete);
    let reset: Rc<dyn Fn(MouseEvent)> = Rc::new(reset);
    let save: Rc<dyn Fn(MouseEvent)> = Rc::new(save);
    html! {
        <div id="save-settings-wrapper">
            if state.get().show_danger_zone {
                <div id="danger-zone">
                    <button
                        id="psp-expression-editor-button-delete"
                        onmousedown={
                            let delete = delete.clone();
                            move |event: MouseEvent| delete(event)
                        }
                        disabled={state.get().disable_delete.then_some("disabled")}
                        class={"psp-expression-editor__button"}
                    >
                        "Delete Column"
                    </button>
                </div>
            }
            <div id="save-settings">
                if state.get().is_save {
                    <button
                        id="psp-expression-editor-button-reset"
                        onmousedown={
                            let reset = reset.clone();
                            move |event: MouseEvent| reset(event)
                        }
                        disabled={(!state.get().reset_enabled).then_some("disabled")}
                        class={"psp-expression-editor__button"}
                    >
                        "Reset"
                    </button>
                }
                <button
                    id="psp-expression-editor-button-save"
                    onmousedown={
                        let save = save.clone();
                        move |event: MouseEvent| save(event)
                    }
                    disabled={(!state.get().save_enabled).then_some("disabled")}
                    class={"psp-expression-editor__button"}
                >
                    { if state.get().is_save { "Save" } else { "Create" } }
                </button>
            </div>
        </div>
    }
}
