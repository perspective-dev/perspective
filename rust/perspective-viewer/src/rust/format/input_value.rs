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

use std::ops::RangeBounds;
use std::str::FromStr;

use icu_calendar::{Date, Iso};
use icu_datetime::input::{UtcOffset, ZonedDateTime};

use super::datetime::fixed_offset;
use super::locale_data::LocaleData;

const DAY_MS: i64 = 86_400_000;

fn utc_offset(data: &dyn LocaleData, zone: &str, epoch_ms: i64) -> Option<i32> {
    fixed_offset(zone).or_else(|| Some(data.utc_offset(zone, epoch_ms)?.offset))
}

fn local(epoch_ms: f64, offset: i32) -> Option<ZonedDateTime<Iso, UtcOffset>> {
    let offset = UtcOffset::try_from_seconds(offset).ok()?;
    epoch_ms.is_finite().then(|| {
        ZonedDateTime::from_epoch_milliseconds_and_utc_offset(epoch_ms.floor() as i64, offset)
    })
}

fn number<T: FromStr>(text: &str, len: impl RangeBounds<usize>) -> Option<T> {
    (len.contains(&text.len()) && text.bytes().all(|x| x.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

fn date(text: &str) -> Option<Date<Iso>> {
    let mut parts = text.splitn(3, '-');
    let year = number(parts.next()?, 4..)?;
    let month = number(parts.next()?, 2..=2)?;
    let day = number(parts.next()?, 2..=2)?;
    Date::try_new_iso(year, month, day).ok()
}

fn local_epoch_ms(value: &str) -> Option<i64> {
    let (day, time) = value.split_once('T')?;
    let (clock, fraction) = time
        .split_once('.')
        .map_or((time, None), |(clock, fraction)| (clock, Some(fraction)));

    let mut clock = clock.splitn(3, ':');
    let hour: i64 = number(clock.next()?, 2..=2).filter(|x| *x < 24)?;
    let minute: i64 = number(clock.next()?, 2..=2).filter(|x| *x < 60)?;
    let second: i64 = clock
        .next()
        .map_or(Some(0), |x| number(x, 2..=2))
        .filter(|x| *x < 60)?;

    let millis = match fraction {
        Some(x) => number::<i64>(x, 1..=3)? * 10_i64.pow(3 - x.len() as u32),
        None => 0,
    };

    let days = date(day)?.to_rata_die() - Date::try_new_iso(1970, 1, 1).ok()?.to_rata_die();
    Some(days * DAY_MS + ((hour * 60 + minute) * 60 + second) * 1000 + millis)
}

/// The `datetime-local` input value of the instant `epoch_ms` in the time
/// zone `zone`.
pub fn datetime_input_value(data: &dyn LocaleData, zone: &str, epoch_ms: f64) -> Option<String> {
    let offset = utc_offset(data, zone, epoch_ms.floor() as i64)?;
    let local = local(epoch_ms, offset)?;
    let year = local.date.year().extended_year();
    (year >= 1).then(|| {
        format!(
            "{year:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}",
            local.date.month().ordinal,
            local.date.day_of_month().0,
            local.time.hour.number(),
            local.time.minute.number(),
            local.time.second.number(),
            local.time.subsecond.number() / 1_000_000,
        )
    })
}

/// The instant the `datetime-local` input value `value` names in the time zone
/// `zone`, taking the earlier of a repeated time and moving a skipped one
/// later by the length of the gap.
pub fn parse_datetime_input_value(data: &dyn LocaleData, zone: &str, value: &str) -> Option<f64> {
    let local = local_epoch_ms(value)?;
    let before = utc_offset(data, zone, local - DAY_MS)?;
    let after = utc_offset(data, zone, local + DAY_MS)?;
    let valid = |offset: i32| {
        let instant = local - i64::from(offset) * 1000;
        (utc_offset(data, zone, instant) == Some(offset)).then_some(instant)
    };

    let instant = [before, after]
        .into_iter()
        .filter_map(valid)
        .min()
        .unwrap_or(local - i64::from(before) * 1000);

    Some(instant as f64)
}

/// The `date` input value of the UTC day of the instant `epoch_ms`.
pub fn date_input_value(epoch_ms: f64) -> Option<String> {
    let local = local(epoch_ms, 0)?;
    let year = local.date.year().extended_year();
    (year >= 1).then(|| {
        format!(
            "{year:04}-{:02}-{:02}",
            local.date.month().ordinal,
            local.date.day_of_month().0,
        )
    })
}

/// The `date` input value `value` normalized, or `None` when it names no day.
pub fn parse_date_input_value(value: &str) -> Option<String> {
    let day = date(value)?;
    Some(format!(
        "{:04}-{:02}-{:02}",
        day.year().extended_year(),
        day.month().ordinal,
        day.day_of_month().0,
    ))
}
