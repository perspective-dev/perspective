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

//! The `number_format` editor of numeric columns.

mod types;

use std::rc::Rc;

use perspective_ui::{Dyn, View, component, html, untracked};

use self::types::{NotationName, NumberStyle};
use crate::components::style_fields::OnChange;
use crate::config::*;
use crate::ui::form::{
    NumberField, NumberRangeField, OptionalField, Select, SelectEntry, select_enum_field,
};

/// The stored config, with the defaults' style and notation where it has
/// none.
fn effective(
    restored: &CustomNumberFormatConfig,
    defaults: &NumberFormatDefaults,
) -> CustomNumberFormatConfig {
    let mut config = restored.clone();
    if config._style.is_none() && defaults.style != NumberFormatStyle::Decimal {
        config._style = Some(defaults.style.clone());
    }

    if config._notation.is_none() && defaults.notation != Notation::Standard {
        config._notation = Some(defaults.notation.clone());
    }

    config
}

#[derive(Clone)]
struct Form {
    config: Dyn<CustomNumberFormatConfig>,
    defaults: Dyn<NumberFormatDefaults>,
    on_change: OnChange,
    keys: Vec<String>,
}

impl Form {
    fn edit(&self, f: impl FnOnce(&mut CustomNumberFormatConfig, &NumberFormatDefaults)) {
        let (mut config, defaults) = untracked(|| (self.config.get(), self.defaults.get()));
        f(&mut config, &defaults);
        let filtered = config.filter_default(&defaults);
        let mut value = serde_json::Map::new();
        if filtered != CustomNumberFormatConfig::default() {
            value.insert(
                "number_format".to_owned(),
                serde_json::to_value(&filtered).unwrap_or(serde_json::Value::Null),
            );
        }

        (self.on_change)(ColumnConfigFieldUpdate {
            keys: self.keys.clone(),
            value,
        });
    }

    /// A handler which applies `f` to the config.
    fn on<T: 'static>(
        &self,
        f: impl Fn(&mut CustomNumberFormatConfig, &NumberFormatDefaults, T) + 'static,
    ) -> Rc<dyn Fn(T)> {
        let form = self.clone();
        Rc::new(move |value| form.edit(|config, defaults| f(config, defaults, value)))
    }

    fn currency(&self) -> Option<CurrencyNumberFormatStyle> {
        match self.config.get()._style {
            Some(NumberFormatStyle::Currency(x)) => Some(x),
            _ => None,
        }
    }

    fn unit(&self) -> Option<UnitNumberFormatStyle> {
        match self.config.get()._style {
            Some(NumberFormatStyle::Unit(x)) => Some(x),
            _ => None,
        }
    }

    fn select<T, G, D, S>(&self, label: &'static str, get: G, default: D, set: S) -> View
    where
        T: strum::IntoEnumIterator + std::fmt::Display + Default + PartialEq + Clone + 'static,
        G: Fn(&CustomNumberFormatConfig, &NumberFormatDefaults) -> T + 'static,
        D: Fn(&NumberFormatDefaults) -> Option<T> + 'static,
        S: Fn(&mut CustomNumberFormatConfig, &NumberFormatDefaults, Option<T>) + 'static,
    {
        let config = self.config.clone();
        let defaults = self.defaults.clone();
        let current = Dyn::new(move || get(&config.get(), &defaults.get()));
        let defaults = self.defaults.clone();
        select_enum_field(
            label,
            current,
            Dyn::new(move || default(&defaults.get())),
            self.on(set),
        )
    }
}

#[component]
pub fn CustomNumberFormat(
    restored: Dyn<CustomNumberFormatConfig>,
    defaults: Dyn<NumberFormatDefaults>,
    is_float: bool,
    on_change: OnChange,
    keys: Vec<String>,
) -> View {
    let config = {
        let defaults = defaults.clone();
        Dyn::new(move || effective(&restored.get(), &defaults.get()))
    };

    let form = Form {
        config,
        defaults,
        on_change,
        keys,
    };

    html! {
        {..style_section(&form)}
        {..digits_section(&form, is_float)}
        {..misc_section(&form)}
    }
}

fn style_section(form: &Form) -> View {
    let style = form.select(
        "style",
        |config, _| {
            config
                ._style
                .as_ref()
                .map(NumberStyle::from)
                .unwrap_or_default()
        },
        |defaults| Some(NumberStyle::from(&defaults.style)),
        |config, _, style: Option<NumberStyle>| {
            config._style = Some(match style.unwrap_or_default() {
                NumberStyle::Decimal => NumberFormatStyle::Decimal,
                NumberStyle::Percent => NumberFormatStyle::Percent,
                NumberStyle::Currency => {
                    NumberFormatStyle::Currency(CurrencyNumberFormatStyle::default())
                },
                NumberStyle::Unit => NumberFormatStyle::Unit(UnitNumberFormatStyle {
                    unit: Unit::default(),
                    unit_display: None,
                }),
            });
        },
    );

    let form = form.clone();
    html! {
        {..style}
        if form.currency().is_some() {
            {..currency_section(&form)}
        } else if form.unit().is_some() {
            {..unit_section(&form)}
        }
    }
}

fn edit_currency(
    config: &mut CustomNumberFormatConfig,
    f: impl FnOnce(&mut CurrencyNumberFormatStyle),
) {
    if let Some(NumberFormatStyle::Currency(style)) = &mut config._style {
        f(style);
    }
}

fn edit_unit(config: &mut CustomNumberFormatConfig, f: impl FnOnce(&mut UnitNumberFormatStyle)) {
    if let Some(NumberFormatStyle::Unit(style)) = &mut config._style {
        f(style);
    }
}

fn currency_style(config: &CustomNumberFormatConfig) -> Option<&CurrencyNumberFormatStyle> {
    match &config._style {
        Some(NumberFormatStyle::Currency(x)) => Some(x),
        _ => None,
    }
}

fn unit_style(config: &CustomNumberFormatConfig) -> Option<&UnitNumberFormatStyle> {
    match &config._style {
        Some(NumberFormatStyle::Unit(x)) => Some(x),
        _ => None,
    }
}

fn currency_section(form: &Form) -> View {
    let code = form.select(
        "currency",
        |config, _| {
            currency_style(config)
                .map(|x| x.currency)
                .unwrap_or_default()
        },
        |_| None,
        |config, _, value: Option<CurrencyCode>| {
            edit_currency(config, |x| x.currency = value.unwrap_or_default())
        },
    );

    let display = form.select(
        "currency-display",
        |config, _| {
            currency_style(config)
                .and_then(|x| x.currency_display)
                .unwrap_or_default()
        },
        |_| None,
        |config, _, value: Option<CurrencyDisplay>| {
            edit_currency(config, |x| x.currency_display = value)
        },
    );

    let sign = form.select(
        "currency-sign",
        |config, _| {
            currency_style(config)
                .and_then(|x| x.currency_sign)
                .unwrap_or_default()
        },
        |_| None,
        |config, _, value: Option<CurrencySign>| edit_currency(config, |x| x.currency_sign = value),
    );

    html! {
        {..code}
        {..display}
        {..sign}
    }
}

fn unit_section(form: &Form) -> View {
    let unit = form.select(
        "unit",
        |config, _| unit_style(config).map(|x| x.unit).unwrap_or_default(),
        |_| None,
        |config, _, value: Option<Unit>| edit_unit(config, |x| x.unit = value.unwrap_or_default()),
    );

    let display = form.select(
        "unit-display",
        |config, _| {
            unit_style(config)
                .and_then(|x| x.unit_display)
                .unwrap_or_default()
        },
        |_| None,
        |config, _, value: Option<UnitDisplay>| edit_unit(config, |x| x.unit_display = value),
    );

    html! {
        {..unit}
        {..display}
    }
}

fn digits_section(form: &Form, is_float: bool) -> View {
    let defaults = form.defaults.clone();
    let current = form.config.clone();
    let on_digits = form.on(|config, _, value| config.minimum_integer_digits = value);
    let form = form.clone();
    html! {
        <NumberField
            label={"minimum-integer-digits".to_owned()}
            min={|| Some(1.)}
            max={|| Some(21.)}
            step={|| Some(1.)}
            default={move || defaults.get().minimum_integer_digits}
            current={move || current.get().minimum_integer_digits}
            on_change={on_digits.clone()}
        />
        if is_float {
            {..float_section(&form)}
        } else {
            {..rounding_increment(&form)}
        }
    }
}

fn rounding_increment(form: &Form) -> View {
    let choices = std::iter::once(RoundingIncrement::Auto)
        .chain(
            ROUNDING_INCREMENTS
                .iter()
                .map(|x| RoundingIncrement::Custom(*x)),
        )
        .collect::<Vec<_>>();

    let entries = Rc::new(
        choices
            .iter()
            .map(|x| SelectEntry::Option(x.to_string()))
            .collect::<Vec<_>>(),
    );

    let set = form.on(|config, _, value: RoundingIncrement| {
        if let RoundingIncrement::Custom(value) = value {
            config.rounding_priority = None;
            config.rounding_increment = Some(value);
            config.maximum_fraction_digits = Some(0.);
            config.minimum_fraction_digits = Some(0.);
        } else {
            config.rounding_increment = None;
        }
    });

    let on_check: Rc<dyn Fn()> = Rc::new({
        let set = set.clone();
        move || set(RoundingIncrement::default())
    });

    let on_select: Rc<dyn Fn(usize)> = Rc::new(move |index| {
        if let Some(value) = choices.get(index) {
            set(value.clone());
        }
    });

    let checked = form.config.clone();
    let selected = form.config.clone();
    html! {
        <div class="row">
            <OptionalField
                label={"rounding-increment".to_owned()}
                on_check={on_check.clone()}
                checked={move || checked.get().rounding_increment.is_some()}
            >
                <Select
                    entries={
                        let entries = entries.clone();
                        move || entries.clone()
                    }
                    selected={
                        let selected = selected.clone();
                        move || {
                            selected
                                .get()
                                .rounding_increment
                                .map(RoundingIncrement::Custom)
                                .unwrap_or_default()
                                .to_string()
                        }
                    }
                    on_select={on_select.clone()}
                />
            </OptionalField>
        </div>
    }
}

/// A pair of digit bounds, each clamped against the other's stored value.
fn clamp_pair(
    value: Option<(f64, f64)>,
    stored: (Option<f64>, Option<f64>),
    default: (f64, f64),
) -> (Option<f64>, Option<f64>) {
    let max = value.map(|(_, x)| x.max(stored.0.unwrap_or(default.0)));
    let min = value.map(|(x, _)| x.min(max.unwrap_or(default.1)));
    (min, max)
}

fn float_section(form: &Form) -> View {
    let fraction = form.on(|config, defaults, value| {
        config.rounding_increment = None;
        (
            config.minimum_fraction_digits,
            config.maximum_fraction_digits,
        ) = clamp_pair(
            value,
            (
                config.minimum_fraction_digits,
                config.maximum_fraction_digits,
            ),
            defaults.fraction,
        );
    });

    let significant = form.on(|config, defaults, value| {
        (
            config.minimum_significant_digits,
            config.maximum_significant_digits,
        ) = clamp_pair(
            value,
            (
                config.minimum_significant_digits,
                config.maximum_significant_digits,
            ),
            defaults.significant,
        );
    });

    let priority = form.select(
        "rounding-priority",
        |config, defaults| {
            config
                .rounding_priority
                .unwrap_or(defaults.rounding_priority)
        },
        |defaults| Some(defaults.rounding_priority),
        |config, _, value: Option<RoundingPriority>| {
            config.rounding_increment = None;
            config.rounding_priority = value;
        },
    );

    let mode = form.select(
        "rounding-mode",
        |config, defaults| config.rounding_mode.unwrap_or(defaults.rounding_mode),
        |defaults| Some(defaults.rounding_mode),
        |config, _, value: Option<RoundingMode>| config.rounding_mode = value,
    );

    let trailing = form.select(
        "trailing-zero-display",
        |config, defaults| {
            config
                .trailing_zero_display
                .unwrap_or(defaults.trailing_zero_display)
        },
        |defaults| Some(defaults.trailing_zero_display),
        |config, _, value: Option<TrailingZeroDisplay>| config.trailing_zero_display = value,
    );

    let increment = rounding_increment(form);
    let config = form.config.clone();
    let defaults = form.defaults.clone();
    html! {
        <div class="row">
            <NumberRangeField
                label={"fractional-digits".to_owned()}
                min={0.}
                max={20.}
                step={1.}
                default={
                    let defaults = defaults.clone();
                    move || defaults.get().fraction
                }
                current={
                    let config = config.clone();
                    let defaults = defaults.clone();
                    move || {
                        let config = config.get();
                        let default = defaults.get().fraction;
                        (
                            config.minimum_fraction_digits.unwrap_or(default.0),
                            config.maximum_fraction_digits.unwrap_or(default.1),
                        )
                    }
                }
                on_change={fraction.clone()}
            />
        </div>
        <div class="row">
            <NumberRangeField
                label={"significant-digits".to_owned()}
                min={1.}
                max={21.}
                step={1.}
                default={
                    let defaults = defaults.clone();
                    move || defaults.get().significant
                }
                current={
                    move || {
                        let config = config.get();
                        let default = defaults.get().significant;
                        (
                            config.minimum_significant_digits.unwrap_or(default.0),
                            config.maximum_significant_digits.unwrap_or(default.1),
                        )
                    }
                }
                on_change={significant.clone()}
            />
        </div>
        {..increment}
        {..priority}
        {..mode}
        {..trailing}
    }
}

fn misc_section(form: &Form) -> View {
    let notation = form.select(
        "notation",
        |config, _| {
            config
                ._notation
                .as_ref()
                .map(NotationName::from)
                .unwrap_or_default()
        },
        |defaults| Some(NotationName::from(&defaults.notation)),
        |config, _, value: Option<NotationName>| {
            config._notation = value.map(|x| match x {
                NotationName::Standard => Notation::Standard,
                NotationName::Scientific => Notation::Scientific,
                NotationName::Engineering => Notation::Engineering,
                NotationName::Compact => Notation::Compact(CompactDisplay::default()),
            });
        },
    );

    let grouping = form.select(
        "use-grouping",
        |config, defaults| config.use_grouping.unwrap_or(defaults.use_grouping),
        |defaults| Some(defaults.use_grouping),
        |config, _, value: Option<UseGrouping>| config.use_grouping = value,
    );

    let sign = form.select(
        "sign-display",
        |config, defaults| config.sign_display.unwrap_or(defaults.sign_display),
        |defaults| Some(defaults.sign_display),
        |config, _, value: Option<SignDisplay>| config.sign_display = value,
    );

    let form = form.clone();
    html! {
        {..notation}
        if matches!(form.config.get()._notation, Some(Notation::Compact(_))) {
            {..compact_display(&form)}
        }
        {..grouping}
        {..sign}
    }
}

fn compact_display(form: &Form) -> View {
    form.select(
        "compact-display",
        |config, _| match config._notation {
            Some(Notation::Compact(x)) => x,
            _ => CompactDisplay::default(),
        },
        |_| None,
        |config, _, value: Option<CompactDisplay>| {
            if let Some(Notation::Compact(old)) = &mut config._notation {
                if let Some(value) = value {
                    *old = value;
                }
            } else {
                tracing::error!("Unreachable change in compact display!");
            }
        },
    )
}
