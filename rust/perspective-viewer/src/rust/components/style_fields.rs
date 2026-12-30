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

//! The Style tab's widgets, one for each primitive
//! [`crate::config::ControlSpec`] variant.

use std::collections::BTreeMap;
use std::rc::Rc;

use perspective_ui::{Dyn, NodeRef, Scope, View, after_commit, component, html, untracked};
use serde_json::Value;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlInputElement, InputEvent, MouseEvent};

use crate::config::{
    Alignment, ColumnConfigFieldUpdate, EnumVariant, FontSize, FontToggle, discrete_pair,
};
use crate::ui::form::multi_stop_gradient_selector::MultiStopGradientSelector;
use crate::ui::form::palette_selector::PaletteSelector;
use crate::ui::form::{
    ColorSelector, NamedValuePicker, NumberField, OptionalField, Select, SelectEntry,
};
use crate::utils::{
    Callback, CssColor, CssGradient, CssKind, CssPalette, GradientStopSpec, LocalFontsAccess,
    NamedValue, canonicalize_css_color, font_family_options, gradient_to_css, local_fonts_access,
    on_local_fonts_changed, palette_name_for, probe_local_fonts_access, read_intl_string,
    request_local_fonts_access,
};

pub type OnChange = Rc<dyn Fn(ColumnConfigFieldUpdate)>;

pub fn emit(on_change: &OnChange, key: &str, value: Option<Value>) {
    let mut map = serde_json::Map::new();
    if let Some(v) = value {
        map.insert(key.to_owned(), v);
    }

    on_change(ColumnConfigFieldUpdate {
        keys: vec![key.to_owned()],
        value: map,
    });
}

fn reset(on_change: &OnChange, key: &str) -> Rc<dyn Fn()> {
    let on_change = on_change.clone();
    let key = key.to_owned();
    Rc::new(move || emit(&on_change, &key, None))
}

fn number(x: f64) -> Value {
    serde_json::Number::from_f64(x)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

#[component]
pub fn BoolField(
    field_key: String,
    default: bool,
    current: Dyn<Option<bool>>,
    on_change: OnChange,
) -> View {
    let value = Dyn::new(move || current.get().unwrap_or(default));
    let checked = {
        let value = value.clone();
        move || value.get() != default
    };

    let id = format!("{field_key}-checkbox");
    let on_input = {
        let on_change = on_change.clone();
        let key = field_key.clone();
        move |event: InputEvent| {
            if let Some(x) = event
                .target()
                .map(|x| x.unchecked_into::<HtmlInputElement>())
            {
                let next = x.checked();
                emit(
                    &on_change,
                    &key,
                    (next != default).then_some(Value::Bool(next)),
                );
            }
        }
    };

    let on_check = reset(&on_change, &field_key);
    let label = value.clone();
    html! {
        <div class="row">
            <OptionalField
                label={field_key.clone()}
                on_check={on_check.clone()}
                checked={checked}
            >
                <div class="bool-field-container">
                    <input
                        type="checkbox"
                        id={id.clone()}
                        prop:checked={value.get()}
                        oninput={on_input.clone()}
                        class={"alternate"}
                    />
                    <label
                        for={id.clone()}
                        class={if label.get() {
                            "bool-field-desc enabled"
                        } else {
                            "bool-field-desc disabled"
                        }}
                    />
                </div>
            </OptionalField>
        </div>
    }
}

#[component]
pub fn NumberFieldPrimitive(
    field_key: String,
    default: f64,
    current: Dyn<Option<f64>>,
    on_change: OnChange,
    include: bool,
    min: Dyn<Option<f64>>,
    max: Dyn<Option<f64>>,
    step: Dyn<Option<f64>>,
) -> View {
    let key = field_key.clone();
    let on_value: Rc<dyn Fn(Option<f64>)> = Rc::new(move |value| match value {
        Some(v) if include || v != default => emit(&on_change, &key, Some(number(v))),
        None if include => emit(&on_change, &key, Some(number(default))),
        _ => emit(&on_change, &key, None),
    });

    html! {
        <NumberField
            label={field_key}
            current={current}
            default={move || default}
            min={min}
            max={max}
            step={step}
            on_change={on_value.clone()}
        />
    }
}

#[component]
pub fn EnumField(
    field_key: String,
    variants: Dyn<Vec<EnumVariant>>,
    default: String,
    current: Dyn<Option<String>>,
    disabled: Option<bool>,
    on_change: OnChange,
) -> View {
    let disabled = disabled.unwrap_or_default();

    let selected = Dyn::new({
        let default = default.clone();
        move || current.get().unwrap_or_else(|| default.clone())
    });

    let checked = {
        let selected = selected.clone();
        let default = default.clone();
        move || selected.get() != default
    };

    let entries = {
        let variants = variants.clone();
        move || {
            Rc::new(
                variants
                    .get()
                    .into_iter()
                    .map(|x| SelectEntry::Option(x.value))
                    .collect::<Vec<_>>(),
            )
        }
    };

    let on_select: Rc<dyn Fn(usize)> = Rc::new({
        let on_change = on_change.clone();
        let key = field_key.clone();
        let variants = variants.clone();
        move |index| {
            if let Some(value) = untracked(|| variants.get().get(index).map(|x| x.value.clone())) {
                emit(
                    &on_change,
                    &key,
                    (value != default).then_some(Value::String(value)),
                );
            }
        }
    });

    let on_check = reset(&on_change, &field_key);
    if disabled {
        let label = move || {
            let selected = selected.get();
            let variants = variants.get();
            let variant = variants.iter().find(|v| v.value == selected);
            variant.and_then(|v| v.label.clone()).unwrap_or(selected)
        };

        return html! {
            <div class="row">
                <OptionalField
                    label={field_key.clone()}
                    on_check={on_check.clone()}
                    checked={|| false}
                >
                    <div class="dropdown-width-container">
                        <select disabled="disabled" class="noselect">
                            <option>{ label() }</option>
                        </select>
                        <span class="select-arrow" />
                    </div>
                </OptionalField>
            </div>
        };
    }

    html! {
        <div class="row">
            <OptionalField
                label={field_key.clone()}
                on_check={on_check.clone()}
                checked={checked}
            >
                <Select
                    entries={entries.clone()}
                    selected={selected.clone()}
                    on_select={on_select.clone()}
                />
            </OptionalField>
        </div>
    }
}

#[component]
pub fn AlignmentField(
    field_key: String,
    default: Option<Alignment>,
    corners: bool,
    current: Dyn<Option<Alignment>>,
    on_change: OnChange,
) -> View {
    let checked = {
        let current = current.clone();
        move || current.get().is_some() && current.get() != default
    };

    let on_check = reset(&on_change, &field_key);
    let id = format!("{field_key}-alignment");
    html! {
        <div class="row">
            <OptionalField
                label={field_key.clone()}
                on_check={on_check.clone()}
                checked={checked}
            >
                <div role="radiogroup" id={id.clone()} class={"alignment-grid"}>
                    for align in Alignment::ALL.map(|x| x.as_str()) {
                        {..alignment_cell(align, &field_key, default, corners, &current, &on_change)}
                    }
                </div>
            </OptionalField>
        </div>
    }
}

fn alignment_cell(
    token: &'static str,
    field_key: &str,
    default: Option<Alignment>,
    corners: bool,
    current: &Dyn<Option<Alignment>>,
    on_change: &OnChange,
) -> Option<View> {
    let align = Alignment::parse(token)?;
    let selected = {
        let current = current.clone();
        move || current.get().or(default) == Some(align)
    };

    let shown = current.clone();
    let checked = selected.clone();
    let key = field_key.to_owned();
    let on_change = on_change.clone();
    Some(html! {
        <button
            type="button"
            role="radio"
            data-align={token}
            aria-checked={checked().to_string()}
            aria-label={align.humanized()}
            onclick={
                let on_change = on_change.clone();
                move |_: MouseEvent| {
                    let value = (Some(align) != default)
                        .then(|| Value::String(align.as_str().to_owned()));

                    emit(&on_change, &key, value);
                }
            }
            disabled={(corners && !align.is_corner()).then_some("disabled")}
            class={if selected() && shown.get().is_none() {
                "alignment-cell is-default"
            } else {
                "alignment-cell"
            }}
        />
    })
}

#[component]
pub fn FontField(
    field_key: String,
    default: String,
    current: Dyn<Option<String>>,
    size: Option<FontSize>,
    size_current: Dyn<Option<f64>>,
    bold: Option<FontToggle>,
    bold_current: Dyn<Option<bool>>,
    italic: Option<FontToggle>,
    italic_current: Dyn<Option<bool>>,
    on_change: OnChange,
) -> View {
    let scope = Scope::current();

    let selected = Dyn::new({
        let default = default.clone();
        move || current.get().unwrap_or_else(|| default.clone())
    });

    let fonts = {
        let selected = selected.clone();
        Rc::new(move || {
            (
                local_fonts_access(),
                font_family_options(&untracked(|| selected.get())),
            )
        })
    };

    let state = scope.state(untracked(|| fonts()));
    let sub = on_local_fonts_changed(Callback::from({
        let fonts = fonts.clone();
        let state = state.clone();
        move |()| state.set(fonts())
    }));

    scope.on_cleanup(move || drop(sub));
    probe_local_fonts_access();
    scope.effect({
        let selected = selected.clone();
        let state = state.clone();
        move || {
            selected.get();
            let fonts = fonts.clone();
            let state = state.clone();
            after_commit(move || state.set(fonts()));
        }
    });

    let entries = {
        let state = state.clone();
        move || {
            Rc::new(
                state
                    .value()
                    .1
                    .iter()
                    .cloned()
                    .map(SelectEntry::Option)
                    .collect::<Vec<_>>(),
            )
        }
    };

    let access = {
        let state = state.clone();
        Dyn::new(move || state.value().0)
    };

    let family_checked = {
        let selected = selected.clone();
        let default = default.clone();
        move || selected.get() != default
    };

    let style_checked = {
        let size = size.clone();
        let size_current = size_current.clone();
        let bold = bold.clone();
        let bold_current = bold_current.clone();
        let italic = italic.clone();
        let italic_current = italic_current.clone();
        move || {
            size.as_ref()
                .is_some_and(|s| size_current.get().is_some_and(|v| v != s.default))
                || bold
                    .as_ref()
                    .is_some_and(|t| bold_current.get().unwrap_or(t.default) != t.default)
                || italic
                    .as_ref()
                    .is_some_and(|t| italic_current.get().unwrap_or(t.default) != t.default)
        }
    };

    let checked = move || family_checked() || style_checked();
    let on_select: Rc<dyn Fn(usize)> = Rc::new({
        let on_change = on_change.clone();
        let key = field_key.clone();
        move |index| {
            if let Some(value) = untracked(|| state.value().1.get(index).cloned()) {
                emit(
                    &on_change,
                    &key,
                    (value != default).then_some(Value::String(value)),
                );
            }
        }
    });

    let on_reset_style: Rc<dyn Fn()> = Rc::new({
        let keys = [
            size.as_ref().map(|s| s.key.clone()),
            bold.as_ref().map(|t| t.key.clone()),
            italic.as_ref().map(|t| t.key.clone()),
            Some(field_key.clone()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();

        let on_change = on_change.clone();
        move || {
            on_change(ColumnConfigFieldUpdate {
                keys: keys.clone(),
                value: serde_json::Map::new(),
            })
        }
    });

    let action = NodeRef::default();
    let slot = access.clone();
    let denied = access.clone();
    let view = {
        let action = action.clone();
        html! {
            <div class="row">
                if matches!(slot.get(), Some(LocalFontsAccess::Prompt)) {
                    <div class="local-fonts-controls">
                        <span
                            ref={action.clone()}
                            id="request-local-fonts"
                            onclick={|_: MouseEvent| request_local_fonts_access()}
                            class="local-fonts-request"
                        />
                    </div>
                } else if matches!(denied.get(), Some(LocalFontsAccess::Denied)) {
                    <div class="local-fonts-controls">
                        <span
                            ref={action.clone()}
                            id="request-local-fonts"
                            class="local-fonts-request blocked"
                        />
                    </div>
                }
                <OptionalField
                    label={field_key}
                    on_check={on_reset_style.clone()}
                    checked={checked}
                >
                    <div class="font-group">
                        <Select
                            wrapper_class="font-group-family"
                            entries={entries.clone()}
                            selected={selected.clone()}
                            on_select={on_select.clone()}
                        />
                        {..size.clone().map(|x| size_input(x, size_current.clone(), on_change.clone()))}
                        {..bold.clone().map(|x| {
                            toggle("font-style-toggle bold", x, bold_current.clone(), on_change.clone())
                        })}
                        {..italic.clone().map(|x| {
                            toggle(
                                "font-style-toggle italic",
                                x,
                                italic_current.clone(),
                                on_change.clone(),
                            )
                        })}
                    </div>
                </OptionalField>
            </div>
        }
    };

    scope.effect(move || {
        let access = access.get();
        let action = action.clone();
        after_commit(move || {
            let Some(elem) = action.cast::<Element>() else {
                return;
            };

            let (slug, fallback) = match access {
                Some(LocalFontsAccess::Denied) => (
                    "local-fonts-blocked-title",
                    "Access to local fonts is blocked for this site. Allow it in the browser's \
                     site settings to list them here.",
                ),
                _ => (
                    "request-local-fonts-title",
                    "Allow access to the fonts installed on this device",
                ),
            };

            let title = read_intl_string(&elem, slug).unwrap_or_else(|| fallback.to_owned());
            let _ = elem.set_attribute("title", &title);
        });
    });

    view
}

fn size_input(size: FontSize, current: Dyn<Option<f64>>, on_change: OnChange) -> View {
    let id = format!("{}-input", size.key);
    let min = size.min.map(|v| v.to_string());
    let max = size.max.map(|v| v.to_string());
    let step = size.step.map(|v| v.to_string());
    html! {
        <input
            type="number"
            id={id.clone()}
            min={min.clone()}
            max={max.clone()}
            step={step.clone()}
            prop:value={current.get().unwrap_or(size.default).to_string()}
            oninput={
                let size = size.clone();
                let on_change = on_change.clone();
                move |event: InputEvent| {
                    if let Some(x) = event
                        .target()
                        .map(|x| x.unchecked_into::<HtmlInputElement>())
                    {
                        let value = x.value_as_number();
                        let value = (value.is_finite() && value != size.default)
                            .then(|| serde_json::Number::from_f64(value).map(Value::Number))
                            .flatten();

                        emit(&on_change, &size.key, value);
                    }
                }
            }
            class={"parameter font-size"}
        />
    }
}

fn toggle(
    class: &'static str,
    toggle: FontToggle,
    current: Dyn<Option<bool>>,
    on_change: OnChange,
) -> View {
    let default = toggle.default;
    let on = Dyn::new(move || current.get().unwrap_or(default));
    let pressed = on.clone();
    let id = format!("{}-toggle", toggle.key);
    html! {
        <span
            id={id.clone()}
            role={"button"}
            aria-pressed={pressed.get().to_string()}
            onclick={
                let on_change = on_change.clone();
                move |_: MouseEvent| {
                    let next = !untracked(|| on.get());
                    let value = (next != toggle.default).then_some(Value::Bool(next));
                    emit(&on_change, &toggle.key, value);
                }
            }
            class={class}
        />
    }
}

/// The CSS value of a color, palette or gradient field, and the named values
/// which can be loaded into it.
#[derive(Clone, Default, PartialEq)]
pub struct CssValue {
    pub current: Option<String>,

    /// Named values (workspace set ∪ theme), for the loader.
    pub named: Rc<Vec<NamedValue>>,

    /// The restored palette — the set Pin adds to.
    pub restored: Rc<BTreeMap<String, String>>,
}

pub type OnPin = Rc<dyn Fn(CssKind, String)>;

/// The parts every CSS field shares.
struct CssField {
    current: Dyn<String>,
    is_modified: Dyn<bool>,
    named: Dyn<Rc<Vec<NamedValue>>>,
    can_pin: Dyn<bool>,
    emit_css: Rc<dyn Fn(String)>,
    on_reset: Rc<dyn Fn()>,
}

impl CssField {
    fn new(
        kind: CssKind,
        field_key: &str,
        default: &str,
        value: Dyn<CssValue>,
        on_change: &OnChange,
    ) -> Self {
        let current = Dyn::new({
            let value = value.clone();
            let default = default.to_owned();
            move || value.get().current.unwrap_or_else(|| default.clone())
        });

        let is_modified = Dyn::new({
            let value = value.clone();
            let default = default.to_owned();
            move || value.get().current.is_some_and(|x| x != default)
        });

        let can_pin = Dyn::new({
            let value = value.clone();
            let current = current.clone();
            let is_modified = is_modified.clone();
            move || {
                is_modified.get()
                    && palette_name_for(&value.get().restored, kind, &current.get()).is_none()
            }
        });

        let emit_css: Rc<dyn Fn(String)> = Rc::new({
            let key = field_key.to_owned();
            let default = default.to_owned();
            let on_change = on_change.clone();
            move |css| {
                let value = (css != default).then(|| Value::String(css));
                emit(&on_change, &key, value);
            }
        });

        Self {
            current,
            is_modified,
            named: Dyn::new(move || value.get().named),
            can_pin,
            emit_css,
            on_reset: reset(on_change, field_key),
        }
    }

    /// The named value loader and pin button, `load`ing a picked literal.
    fn picker(
        &self,
        kind: CssKind,
        load: impl Fn(String) -> String + 'static,
        on_pin: &OnPin,
    ) -> View {
        let named = self.named.clone();
        let entries = self.named.clone();
        let can_pin = self.can_pin.clone();
        let shown = self.can_pin.clone();
        let emit_css = self.emit_css.clone();
        let on_select: Rc<dyn Fn(String)> = Rc::new({
            let named = self.named.clone();
            move |name: String| {
                if let Some(literal) = untracked(|| named_literal(&named.get(), &name)) {
                    emit_css(load(literal));
                }
            }
        });

        let pin: Rc<dyn Fn()> = Rc::new({
            let current = self.current.clone();
            let on_pin = on_pin.clone();
            move || on_pin(kind, untracked(|| current.get()))
        });

        html! {
            if !named.get().is_empty() || shown.get() {
                <NamedValuePicker
                    kind={kind}
                    entries={entries.clone()}
                    on_select={on_select.clone()}
                    can_pin={can_pin.clone()}
                    on_pin={pin.clone()}
                />
            }
        }
    }
}

#[component]
pub fn ColorField(
    field_key: String,
    default: String,
    value: Dyn<CssValue>,
    on_change: OnChange,
    on_pin: OnPin,
) -> View {
    let field = CssField::new(CssKind::Color, &field_key, &default, value, &on_change);
    let color = {
        let current = field.current.clone();
        move || match CssColor::parse(&current.get()) {
            Ok(CssColor::Literal(color)) => color,
            _ => default.clone(),
        }
    };

    let picker = field.picker(CssKind::Color, |x| x, &on_pin);
    let emit_css = field.emit_css.clone();
    let on_color: Rc<dyn Fn(String)> = Rc::new(move |value: String| {
        emit_css(canonicalize_css_color(&value).unwrap_or(value));
    });

    let on_reset = field.on_reset.clone();
    let is_modified = field.is_modified.clone();
    html! {
        <div class="row">
            {..picker}
            <ColorSelector
                color={color}
                on_color={on_color.clone()}
                on_reset={on_reset.clone()}
                is_modified={is_modified}
                label={field_key}
            />
        </div>
    }
}

fn palette_colors(src: &str, default: &str) -> Vec<String> {
    let literal = |css: &str| match CssPalette::parse(css) {
        Ok(CssPalette::Literal(colors)) => Some(colors),
        _ => None,
    };

    literal(src)
        .or_else(|| literal(default))
        .unwrap_or_default()
}

#[component]
pub fn PaletteField(
    field_key: String,
    default: String,
    max: Dyn<Option<usize>>,
    value: Dyn<CssValue>,
    on_change: OnChange,
    on_pin: OnPin,
) -> View {
    let field = CssField::new(CssKind::Palette, &field_key, &default, value, &on_change);
    let values = {
        let current = field.current.clone();
        move || palette_colors(&current.get(), &default)
    };

    let picker = field.picker(CssKind::Palette, |x| x, &on_pin);
    let emit_css = field.emit_css.clone();
    let on_values: Rc<dyn Fn(Vec<String>)> =
        Rc::new(move |values| emit_css(CssPalette::Literal(values).to_css()));

    let on_reset = field.on_reset.clone();
    let is_modified = field.is_modified.clone();
    html! {
        <div class="row">
            {..picker}
            <PaletteSelector
                values={values}
                max={max}
                on_change={on_values.clone()}
                on_reset={on_reset.clone()}
                is_modified={is_modified}
                label={field_key}
            />
        </div>
    }
}

fn gradient_stops(src: &str, default: &str) -> Vec<GradientStopSpec> {
    let literal = |css: &str| match CssGradient::parse(css) {
        Ok(CssGradient::Literal(stops)) => Some(stops),
        _ => None,
    };

    literal(src)
        .or_else(|| literal(default))
        .unwrap_or_default()
}

#[component]
pub fn GradientStopsField(
    field_key: String,
    default: String,
    discrete: bool,
    value: Dyn<CssValue>,
    on_change: OnChange,
    on_pin: OnPin,
) -> View {
    let field = CssField::new(CssKind::Gradient, &field_key, &default, value, &on_change);
    let stops = {
        let current = field.current.clone();
        move || gradient_stops(&current.get(), &default)
    };

    let load = move |literal: String| match CssGradient::parse(&literal) {
        Ok(CssGradient::Literal(stops)) if discrete && stops.len() > 2 => {
            gradient_to_css(&discrete_pair(stops))
        },
        _ => literal,
    };

    let picker = field.picker(CssKind::Gradient, load, &on_pin);
    let emit_css = field.emit_css.clone();
    let on_stops: Rc<dyn Fn(Vec<GradientStopSpec>)> =
        Rc::new(move |stops| emit_css(gradient_to_css(&stops)));

    let on_reset = field.on_reset.clone();
    let is_modified = field.is_modified.clone();
    html! {
        <div class="row">
            {..picker}
            <MultiStopGradientSelector
                stops={stops}
                discrete={discrete}
                on_change={on_stops.clone()}
                on_reset={on_reset.clone()}
                is_modified={is_modified}
                label={field_key}
            />
        </div>
    }
}

pub fn named_literal(named: &[NamedValue], name: &str) -> Option<String> {
    named
        .iter()
        .find(|entry| entry.name == name)
        .map(|entry| entry.value.clone())
}
