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

//! The `date_format` editor of `date` and `datetime` columns.

mod parts;

use std::fmt::Display;
use std::rc::Rc;
use std::sync::LazyLock;

use perspective_ui::{Dyn, View, component, html, untracked};
use strum::IntoEnumIterator;
use web_sys::MouseEvent;

use self::parts::{PartChoice, ShapeEdit, part_choices};
use crate::components::style_fields::OnChange;
use crate::config::*;
use crate::ui::form::{NumberField, select_value_field};

#[derive(Clone)]
struct Form {
    with_time: bool,
    stored: Dyn<DatetimeFormat>,

    /// The format the column inherits when it stores none.
    inherited: Dyn<DatetimeFormat>,
    on_change: OnChange,
    keys: Vec<String>,
}

enum Edit {
    Shape(ShapeEdit),
    ToParts,
    ToPreset,
    Timezone(Option<String>),
    Hour12(Option<bool>),
}

impl Form {
    fn effective(&self) -> DatetimeFormat {
        self.inherited.get().overlay(&self.stored.get())
    }

    fn edit(&self, edit: Edit) {
        let (stored, inherited) = untracked(|| (self.stored.get(), self.inherited.get()));
        let with_time = self.with_time;
        let next = match edit {
            Edit::Shape(edit) => {
                let effective = inherited.overlay(&stored);
                let reset = if effective.has_parts() {
                    parts_reset_shape(&inherited, with_time)
                } else {
                    preset_reset_shape(&inherited, with_time)
                };

                let shape = edit(&effective.shape(), &reset);
                if !shape.has_shape() {
                    return;
                }

                stored.with_shape(&shape)
            },
            Edit::ToParts => stored.with_shape(&parts_reset_shape(&inherited, with_time)),
            Edit::ToPreset => stored.with_shape(&preset_reset_shape(&inherited, with_time)),
            Edit::Timezone(time_zone) => DatetimeFormat {
                time_zone: time_zone.filter(|tz| *tz != inherited_time_zone(&inherited)),
                ..stored
            },
            Edit::Hour12(hour12) => DatetimeFormat {
                hour12: hour12.filter(|h| *h != inherited_hour12(&inherited)),
                ..stored
            },
        };

        let stored = next.diff(&inherited);
        let mut value = serde_json::Map::new();
        if !stored.is_empty()
            && let Ok(format) = serde_json::to_value(&stored)
        {
            value.insert("date_format".to_owned(), format);
        }

        (self.on_change)(ColumnConfigFieldUpdate {
            keys: self.keys.clone(),
            value,
        });
    }

    fn on_shape(&self) -> Rc<dyn Fn(ShapeEdit)> {
        let form = self.clone();
        Rc::new(move |edit| form.edit(Edit::Shape(edit)))
    }

    /// The effective shape.
    fn shape(&self) -> Dyn<DatetimeFormat> {
        let form = self.clone();
        Dyn::new(move || form.effective().shape())
    }

    /// The shape a per-part field's reset restores.
    fn parts_default(&self) -> Dyn<DatetimeFormat> {
        let form = self.clone();
        Dyn::new(move || parts_reset_shape(&form.inherited.get(), form.with_time))
    }

    /// The preset a field's reset restores.
    fn preset_default(&self) -> Dyn<DatetimeFormat> {
        let form = self.clone();
        Dyn::new(move || preset_reset_shape(&form.inherited.get(), form.with_time))
    }
}

fn parts_reset_shape(inherited: &DatetimeFormat, with_time: bool) -> DatetimeFormat {
    if inherited.has_parts() {
        inherited.shape()
    } else {
        DatetimeFormat::parts_base(with_time)
    }
}

fn preset_reset_shape(inherited: &DatetimeFormat, with_time: bool) -> DatetimeFormat {
    if inherited.has_preset() {
        inherited.shape()
    } else {
        DatetimeFormat::base(with_time)
    }
}

fn inherited_time_zone(format: &DatetimeFormat) -> String {
    format
        .time_zone
        .clone()
        .unwrap_or_else(|| crate::plugin_utils::local_time_zone().to_owned())
}

fn inherited_hour12(format: &DatetimeFormat) -> bool {
    format.hour12.unwrap_or(*USER_HOUR12)
}

fn hour_label(hour12: bool) -> &'static str {
    if hour12 { "12 Hour" } else { "24 Hour" }
}

thread_local! {
    static ALL_TIMEZONES: LazyLock<Rc<Vec<String>>> =
        LazyLock::new(|| Rc::new(crate::plugin_utils::time_zones()));
}

static USER_HOUR12: LazyLock<bool> =
    LazyLock::new(|| crate::format::prefers_hour12(crate::plugin_utils::languages()));

#[component]
pub fn DatetimeColumnStyle(
    enable_time_config: bool,
    stored: Dyn<DatetimeFormat>,
    inherited: Dyn<DatetimeFormat>,
    on_change: OnChange,
    keys: Vec<String>,
) -> View {
    let form = Form {
        with_time: enable_time_config,
        stored,
        inherited,
        on_change,
        keys,
    };

    let zone = enable_time_config.then(|| time_zone_field(&form));
    let hours = enable_time_config.then(|| hours_field(&form));
    let shown = form;
    html! {
        <div id="column-style-container" class="datetime-column-style-container">
            {..zone}
            {..hours}
            if shown.effective().has_parts() {
                if enable_time_config {
                    <div class="row">
                        <button
                            id="datetime_format"
                            data-title="Custom"
                            data-title-hover="Switch to Simple"
                            onclick={
                                let shown = shown.clone();
                                move |_: MouseEvent| shown.edit(Edit::ToPreset)
                            }
                        />
                    </div>
                    {..custom_fields(&shown)}
                }
            } else {
                if enable_time_config {
                    <div class="row">
                        <button
                            id="datetime_format"
                            data-title="Simple"
                            data-title-hover="Switch to Custom"
                            onclick={
                                let shown = shown.clone();
                                move |_: MouseEvent| shown.edit(Edit::ToParts)
                            }
                        />
                    </div>
                }
                {..simple_fields(&shown)}
            }
        </div>
    }
}

fn time_zone_field(form: &Form) -> View {
    let current = form.clone();
    let inherited = form.inherited.clone();
    let form = form.clone();
    select_value_field(
        "timezone",
        Dyn::new(|| ALL_TIMEZONES.with(|x| (**x).clone())),
        Dyn::new(move || inherited_time_zone(&current.effective())),
        Dyn::new(move || inherited_time_zone(&inherited.get())),
        Rc::new(move |x| form.edit(Edit::Timezone(x))),
        Dyn::constant(None),
    )
}

fn hours_field(form: &Form) -> View {
    let current = form.clone();
    let inherited = form.inherited.clone();
    let form = form.clone();
    select_value_field(
        "hours",
        Dyn::new(|| Rc::new(vec!["12 Hour", "24 Hour"])),
        Dyn::new(move || hour_label(inherited_hour12(&current.effective()))),
        Dyn::new(move || hour_label(inherited_hour12(&inherited.get()))),
        Rc::new(move |x: Option<&'static str>| form.edit(Edit::Hour12(x.map(|x| x == "12 Hour")))),
        Dyn::constant(None),
    )
}

fn shown_parts(format: &DatetimeFormat) -> usize {
    [
        format.weekday.is_some(),
        format.year.is_some(),
        format.month.is_some(),
        format.day.is_some(),
        format.hour.is_some(),
        format.minute.is_some(),
        format.second.is_some(),
    ]
    .into_iter()
    .filter(|shown| *shown)
    .count()
}

fn part_field<T>(
    form: &Form,
    label: &'static str,
    get: fn(&DatetimeFormat) -> Option<T>,
    set: fn(&mut DatetimeFormat, Option<T>),
) -> View
where
    T: Copy + Display + PartialEq + IntoEnumIterator + 'static,
{
    let shape = form.shape();
    let values = {
        let shape = shape.clone();
        Dyn::new(move || {
            let shape = shape.get();
            part_choices::<T>(get(&shape).is_none() || shown_parts(&shape) > 1)
        })
    };

    let default = form.parts_default();
    let on_shape = form.on_shape();
    select_value_field(
        label,
        values,
        Dyn::new(move || PartChoice::from(get(&shape.get()))),
        Dyn::new(move || PartChoice::from(get(&default.get()))),
        Rc::new(move |choice| {
            on_shape(Rc::new(
                move |shape: &DatetimeFormat, reset: &DatetimeFormat| {
                    let mut next = shape.clone();
                    set(&mut next, PartChoice::resolve(choice, get(reset)));
                    next
                },
            ))
        }),
        Dyn::constant(None),
    )
}

fn fraction(format: &DatetimeFormat) -> f64 {
    format
        .fractional_second_digits
        .map(|x| x.get() as f64)
        .unwrap_or(0.)
}

/// The per-part `Intl.DateTimeFormat` editor.
fn custom_fields(form: &Form) -> View {
    let year = part_field::<DatetimeNumericPart>(form, "year", |f| f.year, |f, x| f.year = x);
    let month = part_field::<DatetimeMonthPart>(form, "month", |f| f.month, |f, x| f.month = x);
    let day = part_field::<DatetimeNumericPart>(form, "day", |f| f.day, |f, x| f.day = x);
    let weekday =
        part_field::<DatetimeTextPart>(form, "weekday", |f| f.weekday, |f, x| f.weekday = x);

    let hour = part_field::<DatetimeNumericPart>(form, "hour", |f| f.hour, |f, x| f.hour = x);
    let minute =
        part_field::<DatetimeNumericPart>(form, "minute", |f| f.minute, |f, x| f.minute = x);

    let second =
        part_field::<DatetimeNumericPart>(form, "second", |f| f.second, |f, x| f.second = x);

    let on_shape = form.on_shape();
    let on_fraction: Rc<dyn Fn(Option<f64>)> = Rc::new(move |digits: Option<f64>| {
        on_shape(Rc::new(
            move |shape: &DatetimeFormat, reset: &DatetimeFormat| DatetimeFormat {
                fractional_second_digits: digits.map_or(reset.fractional_second_digits, |x| {
                    FractionalSecondDigits::new(x as u8)
                }),
                ..shape.clone()
            },
        ))
    });

    let default = form.parts_default();
    let shape = form.shape();
    html! {
        {..year}
        {..month}
        {..day}
        {..weekday}
        {..hour}
        {..minute}
        {..second}
        <NumberField
            label={"fractional-seconds".to_owned()}
            min={|| Some(0.)}
            max={|| Some(3.)}
            step={|| Some(1.)}
            default={move || fraction(&default.get())}
            current={move || Some(fraction(&shape.get()))}
            on_change={on_fraction.clone()}
        />
    }
}

/// The `dateStyle`/`timeStyle` editor.
fn simple_fields(form: &Form) -> View {
    let with_time = form.with_time;
    let shape = form.shape();
    let default = form.preset_default();
    let date_values = {
        let shape = shape.clone();
        Dyn::new(move || {
            part_choices::<SimpleDatetimeFormat>(with_time && shape.get().time_style.is_some())
        })
    };

    let time_values = {
        let shape = shape.clone();
        Dyn::new(move || part_choices::<SimpleDatetimeFormat>(shape.get().date_style.is_some()))
    };

    let date = {
        let shape = shape.clone();
        let default = default.clone();
        let on_shape = form.on_shape();
        select_value_field(
            "date-style",
            date_values,
            Dyn::new(move || PartChoice::from(shape.get().date_style)),
            Dyn::new(move || PartChoice::from(default.get().date_style)),
            Rc::new(move |choice| {
                on_shape(Rc::new(
                    move |shape: &DatetimeFormat, reset: &DatetimeFormat| DatetimeFormat {
                        date_style: PartChoice::resolve(choice, reset.date_style),
                        ..shape.clone()
                    },
                ))
            }),
            Dyn::constant(None),
        )
    };

    let time = with_time.then(|| {
        let on_shape = form.on_shape();
        select_value_field(
            "time-style",
            time_values,
            Dyn::new(move || PartChoice::from(shape.get().time_style)),
            Dyn::new(move || PartChoice::from(default.get().time_style)),
            Rc::new(move |choice| {
                on_shape(Rc::new(
                    move |shape: &DatetimeFormat, reset: &DatetimeFormat| DatetimeFormat {
                        time_style: PartChoice::resolve(choice, reset.time_style),
                        ..shape.clone()
                    },
                ))
            }),
            Dyn::constant(None),
        )
    });

    html! {
        {..date}
        {..time}
    }
}
