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

mod enums;
pub use enums::*;
use serde::{Deserialize, Serialize};
use strum::{Display, EnumIter};

/// The `style` family of a numeric column's `number_format` — serialized
/// FLATTENED into [`CustomNumberFormatConfig`]'s object, discriminated by
/// the `style` key (`"decimal"` default, `"currency"` + `currency`/
/// `currencyDisplay`/`currencySign`, `"percent"`, `"unit"` + `unit`/
/// `unitDisplay`), mirroring `Intl.NumberFormat` options.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Clone, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", tag = "style")]
pub enum NumberFormatStyle {
    #[default]
    Decimal,
    Currency(CurrencyNumberFormatStyle),
    Percent,
    Unit(UnitNumberFormatStyle),
}

#[derive(
    Default,
    Serialize,
    Deserialize,
    Debug,
    PartialEq,
    Clone,
    Copy,
    EnumIter,
    Display,
    schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum CurrencyDisplay {
    Code,
    #[default]
    Symbol,
    NarrowSymbol,
    Name,
}

#[derive(
    Default,
    Serialize,
    Deserialize,
    Debug,
    PartialEq,
    Clone,
    Copy,
    EnumIter,
    Display,
    schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum CurrencySign {
    #[default]
    Standard,
    Accounting,
}

#[derive(Default, Serialize, Deserialize, Debug, PartialEq, Clone, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CurrencyNumberFormatStyle {
    #[serde(default)]
    pub currency: CurrencyCode,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency_display: Option<CurrencyDisplay>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency_sign: Option<CurrencySign>,
}

#[derive(
    Serialize,
    Deserialize,
    Default,
    Debug,
    PartialEq,
    Clone,
    Copy,
    EnumIter,
    Display,
    schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum UnitDisplay {
    #[default]
    Short,
    Narrow,
    Long,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnitNumberFormatStyle {
    #[serde(default)]
    pub unit: Unit,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_display: Option<UnitDisplay>,
}

#[derive(
    Serialize,
    Deserialize,
    Default,
    Debug,
    PartialEq,
    Clone,
    Copy,
    EnumIter,
    Display,
    schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum RoundingPriority {
    #[default]
    Auto,
    MorePrecision,
    LessPrecision,
}

#[derive(
    Serialize,
    Deserialize,
    Default,
    Debug,
    PartialEq,
    Clone,
    Copy,
    EnumIter,
    Display,
    schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum RoundingMode {
    Ceil,
    Floor,
    Expand,
    Trunc,
    HalfCeil,
    HalfFloor,
    #[default]
    HalfExpand,
    HalfTrunc,
    HalfEven,
}

#[derive(Default, Debug, PartialEq, Clone, schemars::JsonSchema)]
pub enum RoundingIncrement {
    #[default]
    Auto,
    Custom(f64),
}
impl std::fmt::Display for RoundingIncrement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RoundingIncrement::Auto => f.write_str("Auto"),
            RoundingIncrement::Custom(val) => f.write_fmt(format_args!("{val}")),
        }
    }
}

pub const ROUNDING_INCREMENTS: [f64; 15] = [
    1., 2., 5., 10., 20., 25., 50., 100., 200., 250., 500., 1000., 2000., 2500., 5000.,
];

#[derive(
    Serialize,
    Deserialize,
    Default,
    Debug,
    PartialEq,
    Clone,
    Copy,
    EnumIter,
    Display,
    schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum TrailingZeroDisplay {
    #[default]
    Auto,
    StripIfInteger,
}

/// The `notation` family of a numeric column's `number_format` —
/// serialized FLATTENED into [`CustomNumberFormatConfig`]'s object,
/// discriminated by the `notation` key (`"standard"` default,
/// `"scientific"`, `"engineering"`, `"compact"` + `compactDisplay`),
/// mirroring `Intl.NumberFormat` options.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Clone, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", tag = "notation")]
pub enum Notation {
    #[default]
    Standard,
    Scientific,
    Engineering,
    Compact(CompactDisplay),
}

#[derive(
    Serialize,
    Deserialize,
    Default,
    Debug,
    PartialEq,
    Clone,
    Copy,
    EnumIter,
    Display,
    schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase", tag = "compactDisplay")]
pub enum CompactDisplay {
    #[default]
    Short,
    Long,
}

#[derive(
    Serialize,
    Deserialize,
    Default,
    Debug,
    PartialEq,
    Clone,
    Copy,
    EnumIter,
    Display,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum UseGrouping {
    Always,

    #[default]
    Auto,
    Min2, // default if notation is compact

    #[serde(untagged)]
    False(bool),
}

#[derive(
    Serialize,
    Deserialize,
    Default,
    Debug,
    PartialEq,
    Clone,
    Copy,
    EnumIter,
    Display,
    schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum SignDisplay {
    #[default]
    Auto,
    Always,
    ExceptZero,
    Negative,
    Never,
}

/// A numeric column's `number_format` (`columns_config` value) —
/// `Intl.NumberFormat`-shaped options, written by the Style tab's number
/// format editor and read by `plugin_utils.formatter()`. The `style` and
/// `notation` families ([`NumberFormatStyle`] / [`Notation`]) are serde-
/// FLATTENED into this object but `#[schemars(skip)]`'d from the generated
/// type — the package's `NumberFormatConfig` re-composes the
/// full wire type as `CustomNumberFormatConfig & Partial<NumberFormatStyle>
/// & Partial<Notation>` (see `plugin_utils/native.ts`).
#[derive(Serialize, Deserialize, Debug, Default, PartialEq, Clone, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CustomNumberFormatConfig {
    #[serde(flatten)]
    #[schemars(skip)]
    pub _style: Option<NumberFormatStyle>,

    // see Digit Options
    // https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/NumberFormat/NumberFormat#minimumintegerdigits
    // these min/max props can all be specified but it results in possible
    // conflicts may consider making them distinct options
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimum_integer_digits: Option<f64>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimum_fraction_digits: Option<f64>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub maximum_fraction_digits: Option<f64>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimum_significant_digits: Option<f64>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub maximum_significant_digits: Option<f64>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub rounding_priority: Option<RoundingPriority>,

    // specific values https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/NumberFormat/NumberFormat#roundingincrement
    // Only available with automatic rounding priority
    // Cannot be mixed with sigfig rounding. (Does this mean max/min sigfig must
    // be unset?)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rounding_increment: Option<f64>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub rounding_mode: Option<RoundingMode>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub trailing_zero_display: Option<TrailingZeroDisplay>,

    #[serde(flatten)]
    #[schemars(skip)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub _notation: Option<Notation>,

    /// NOTE (audit 2026-08-05): serialized values are the STRINGS
    /// `"always"`/`"auto"`/`"min2"` or the untagged BOOLEAN `false` —
    /// the former hand-written TS `useGrouping?: boolean` was wrong for
    /// the string cases.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub use_grouping: Option<UseGrouping>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub sign_display: Option<SignDisplay>,
}

/// The active plugin's `NumberFormat` default overlaid on the built-in
/// `number_format` values.
#[derive(Clone, Debug, PartialEq)]
pub struct NumberFormatDefaults {
    pub is_float: bool,
    pub style: NumberFormatStyle,
    pub notation: Notation,
    pub minimum_integer_digits: f64,
    pub fraction: (f64, f64),
    pub significant: (f64, f64),
    pub rounding_priority: RoundingPriority,
    pub rounding_mode: RoundingMode,
    pub trailing_zero_display: TrailingZeroDisplay,
    pub use_grouping: UseGrouping,
    pub sign_display: SignDisplay,
}

impl NumberFormatDefaults {
    pub fn builtin(is_float: bool) -> Self {
        Self {
            is_float,
            style: NumberFormatStyle::default(),
            notation: Notation::default(),
            minimum_integer_digits: 1.,
            fraction: if is_float { (2., 2.) } else { (0., 0.) },
            significant: (1., 21.),
            rounding_priority: RoundingPriority::default(),
            rounding_mode: RoundingMode::default(),
            trailing_zero_display: TrailingZeroDisplay::default(),
            use_grouping: UseGrouping::default(),
            sign_display: SignDisplay::default(),
        }
    }

    /// Overlay a plugin-declared partial default onto [`Self::builtin`].
    pub fn resolve(spec_default: Option<&CustomNumberFormatConfig>, is_float: bool) -> Self {
        let mut out = Self::builtin(is_float);
        let Some(d) = spec_default else {
            return out;
        };

        if let Some(style) = &d._style {
            out.style = style.clone();
        }

        if let Some(notation) = &d._notation {
            out.notation = notation.clone();
        }

        if let Some(v) = d.minimum_integer_digits {
            out.minimum_integer_digits = v;
        }

        if let Some(v) = d.minimum_fraction_digits {
            out.fraction.0 = v;
        }

        if let Some(v) = d.maximum_fraction_digits {
            out.fraction.1 = v;
        }

        if let Some(v) = d.minimum_significant_digits {
            out.significant.0 = v;
        }

        if let Some(v) = d.maximum_significant_digits {
            out.significant.1 = v;
        }

        if let Some(v) = d.rounding_priority {
            out.rounding_priority = v;
        }

        if let Some(v) = d.rounding_mode {
            out.rounding_mode = v;
        }

        if let Some(v) = d.trailing_zero_display {
            out.trailing_zero_display = v;
        }

        if let Some(v) = d.use_grouping {
            out.use_grouping = v;
        }

        if let Some(v) = d.sign_display {
            out.sign_display = v;
        }

        out
    }
}

impl CustomNumberFormatConfig {
    /// `upper` layered over this format field by field, with `style` and
    /// `notation` each taken whole.
    pub fn overlay(&self, upper: &Self) -> Self {
        Self {
            _style: upper._style.clone().or_else(|| self._style.clone()),
            minimum_integer_digits: upper.minimum_integer_digits.or(self.minimum_integer_digits),
            minimum_fraction_digits: upper
                .minimum_fraction_digits
                .or(self.minimum_fraction_digits),
            maximum_fraction_digits: upper
                .maximum_fraction_digits
                .or(self.maximum_fraction_digits),
            minimum_significant_digits: upper
                .minimum_significant_digits
                .or(self.minimum_significant_digits),
            maximum_significant_digits: upper
                .maximum_significant_digits
                .or(self.maximum_significant_digits),
            rounding_priority: upper.rounding_priority.or(self.rounding_priority),
            rounding_increment: upper.rounding_increment.or(self.rounding_increment),
            rounding_mode: upper.rounding_mode.or(self.rounding_mode),
            trailing_zero_display: upper.trailing_zero_display.or(self.trailing_zero_display),
            _notation: upper._notation.clone().or_else(|| self._notation.clone()),
            use_grouping: upper.use_grouping.or(self.use_grouping),
            sign_display: upper.sign_display.or(self.sign_display),
        }
    }

    /// `Err` when either digit range this format resolves to under `is_float`
    /// has its minimum above its maximum.
    pub fn validate(&self, is_float: bool) -> Result<(), String> {
        let defaults = NumberFormatDefaults::resolve(Some(self), is_float);
        for (name, (min, max)) in [
            ("FractionDigits", defaults.fraction),
            ("SignificantDigits", defaults.significant),
        ] {
            if min > max {
                return Err(format!(
                    "`minimum{name}` {min} exceeds `maximum{name}` {max}; set both bounds"
                ));
            }
        }

        Ok(())
    }

    pub fn filter_default(self, defaults: &NumberFormatDefaults) -> Self {
        let (frac_min, frac_max) = defaults.fraction;
        let rounding_increment = self.rounding_increment;
        let use_grouping = self
            .use_grouping
            .filter(|val| *val != defaults.use_grouping);

        let mut minimum_fraction_digits =
            self.minimum_fraction_digits.filter(|val| *val != frac_min);

        let mut maximum_fraction_digits =
            self.maximum_fraction_digits.filter(|val| *val != frac_max);

        let mut show_frac = defaults.is_float
            && (minimum_fraction_digits.is_some()
                || maximum_fraction_digits.is_some()
                || use_grouping.is_some()
                || matches!(
                    self._style,
                    Some(NumberFormatStyle::Percent | NumberFormatStyle::Unit(_))
                ))
            || !defaults.is_float && matches!(self._style, Some(NumberFormatStyle::Currency(_)));

        // Rounding increment does not work unless `minimum_fraction_digits`
        // and `maximum_fraction_digits` are set to 0.
        if rounding_increment.is_some() {
            show_frac = true;
            minimum_fraction_digits = Some(0.);
            maximum_fraction_digits = Some(0.);
        }

        let minimum_significant_digits = self
            .minimum_significant_digits
            .filter(|val| *val != defaults.significant.0);

        let maximum_significant_digits = self
            .maximum_significant_digits
            .filter(|val| *val != defaults.significant.1);

        let show_sig = minimum_significant_digits.is_some() || maximum_significant_digits.is_some();
        Self {
            _style: self._style.filter(|style| *style != defaults.style),
            minimum_integer_digits: self
                .minimum_integer_digits
                .filter(|val| *val != defaults.minimum_integer_digits),
            minimum_fraction_digits: show_frac
                .then_some(minimum_fraction_digits.unwrap_or(frac_min)),
            maximum_fraction_digits: show_frac
                .then_some(maximum_fraction_digits.unwrap_or(frac_max)),
            minimum_significant_digits: show_sig
                .then_some(minimum_significant_digits.unwrap_or(defaults.significant.0)),
            maximum_significant_digits: show_sig
                .then_some(maximum_significant_digits.unwrap_or(defaults.significant.1)),
            rounding_priority: self
                .rounding_priority
                .filter(|val| *val != defaults.rounding_priority),
            rounding_increment,
            rounding_mode: self
                .rounding_mode
                .filter(|val| *val != defaults.rounding_mode),
            trailing_zero_display: self
                .trailing_zero_display
                .filter(|val| *val != defaults.trailing_zero_display),
            _notation: self
                ._notation
                .filter(|notation| *notation != defaults.notation),
            use_grouping,
            sign_display: self
                .sign_display
                .filter(|val| *val != defaults.sign_display),
        }
    }
}
