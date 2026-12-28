//! Compares dates and times, as Ironfly's API can't yet: see `docs/api-requests.md`. Also finds their boundaries.

use crate::Item;
use std::{cmp::Ordering, ops::RangeInclusive};

pub struct Date<'t> {
    /// The year, month and day that the text has, in its own zone. None for a time alone.
    parts: Vec<i64>,
    time: Option<Time<'t>>,
}

/// A leap second is one of its own, so these sort in order.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Time<'t> {
    /// In UTC, since a fixed day.
    minutes: i64,
    second: i64,
    /// Its digits, which sort as text without zeros at the end.
    fraction: &'t str,
}

impl<'t> Date<'t> {
    /// `None` if R4 doesn't allow this text, or the item has another type.
    pub fn read(item: &'t Item) -> Option<Date<'t>> {
        let (date, time) = match item {
            Item::Date(text) => (text.as_str(), None),
            Item::DateTime(text) => match text.split_once('T') {
                Some((date, time)) => (date, Some(time)),
                None => (text.as_str(), None),
            },
            Item::Time(text) => {
                let (parts, time) = (Vec::new(), Some(read_time(text)?));
                return Some(Date { parts, time });
            }
            _ => return None,
        };
        let parts = read_date(date)?;
        let Some(time) = time else {
            return Some(Date { parts, time: None });
        };
        let (time, offset) = split_zone(time)?;
        let mut time = read_time(time)?;
        let [year, month, day] = *parts.as_slice() else {
            return None;
        };
        time.minutes += days(year, month, day) * 24 * 60 - offset;
        let time = Some(time);
        Some(Date { parts, time })
    }

    /// `None` if it depends on what one of them doesn't tell: `2012` is before, in and after `2012-03`.
    pub fn compare(&self, other: &Date) -> Option<Ordering> {
        if let (Some(a), Some(b)) = (&self.time, &other.time) {
            return Some(a.cmp(b));
        }
        // A date has no zone, so it is read in that of the other.
        let differ = self.parts.iter().zip(&other.parts).find(|(a, b)| a != b);
        let same =
            self.parts.len() == other.parts.len() && self.time.is_none() && other.time.is_none();
        match differ {
            Some((a, b)) => Some(a.cmp(b)),
            None => same.then_some(Ordering::Equal),
        }
    }

    /// The first or last moment that `item` can mean, which this was read from: `2012-02` is 2012-02-01 to 2012-02-29.
    /// `None` if R4 has none with so many digits.
    pub fn boundary<'a>(
        &self,
        item: &Item,
        is_high: bool,
        digits: Option<i32>,
    ) -> Option<Item<'a>> {
        let text = item.text()?;
        let zone_at = match text.contains('T') {
            true => text.rfind(['Z', '+', '-'])?,
            false => text.len(),
        };
        let (value, zone) = text.split_at_checked(zone_at)?;
        let rest = match (is_high, self.parts.as_slice()) {
            (false, _) => "0000-01-01T00:00:00.000".into(),
            (true, [year, month]) => {
                format!("0000-00-{}T23:59:59.999", month_length(*year, *month))
            }
            (true, _) => "0000-12-31T23:59:59.999".to_string(),
        };
        // Where each part ends, by the digits up to there.
        let (kind, rest, ends): (fn(String) -> Item<'a>, _, &[_]) = match item {
            Item::Date(_) => (Item::Date, rest.get(..10)?, &[(4, 4), (6, 7), (8, 10)]),
            Item::Time(_) => (Item::Time, rest.get(11..)?, &[(6, 8), (9, 12)]),
            _ => {
                let ends = &[(4, 4), (6, 7), (8, 10), (14, 19), (17, 23)];
                (Item::DateTime, rest.as_str(), ends)
            }
        };
        let full = format!("{value}{}", rest.get(value.len()..).unwrap_or_default());
        let end = match digits {
            Some(digits) => ends.iter().find(|(d, _)| *d == digits)?.1,
            None => full.len(),
        };
        let mut found = full.get(..end)?.to_string();
        if found.contains('T') {
            found += match (zone, is_high) {
                ("", false) => "+14:00",
                ("", true) => "-12:00",
                _ => zone,
            };
        }
        Some(kind(found))
    }
}

/// `2015`, `2015-02` or `2015-02-07`.
fn read_date(text: &str) -> Option<Vec<i64>> {
    let mut parts = Vec::new();
    for part in text.split('-') {
        parts.push(match *parts.as_slice() {
            [] => number(part, 4, 1..=9999)?,
            [_] => number(part, 2, 1..=12)?,
            [year, month] => number(part, 2, 1..=month_length(year, month))?,
            _ => return None,
        });
    }
    Some(parts)
}

/// `13:28:17.239`, with or without the fraction.
fn read_time(text: &str) -> Option<Time<'_>> {
    let (clock, fraction) = text.split_once('.').unwrap_or((text, "0"));
    let mut parts = clock.split(':');
    let hour = number(parts.next()?, 2, 0..=23)?;
    let minute = number(parts.next()?, 2, 0..=59)?;
    let second = number(parts.next()?, 2, 0..=60)?;
    let is_digits = !fraction.is_empty() && fraction.bytes().all(|b| b.is_ascii_digit());
    (is_digits && parts.next().is_none()).then_some(Time {
        minutes: hour * 60 + minute,
        second,
        fraction: fraction.trim_end_matches('0'),
    })
}

/// `13:28:17+02:00` is `13:28:17` and 120 minutes. 14 hours is the most.
fn split_zone(text: &str) -> Option<(&str, i64)> {
    if let Some(time) = text.strip_suffix('Z') {
        return Some((time, 0));
    }
    let (time, zone) = text.split_at_checked(text.rfind(['+', '-'])?)?;
    let sign = if zone.starts_with('-') { -1 } else { 1 };
    let (hour, minute) = zone.get(1..)?.split_once(':')?;
    let minutes = number(hour, 2, 0..=14)? * 60 + number(minute, 2, 0..=59)?;
    (minutes <= 14 * 60).then_some((time, sign * minutes))
}

fn number(text: &str, digits: usize, range: RangeInclusive<i64>) -> Option<i64> {
    let is_digits = text.len() == digits && text.bytes().all(|b| b.is_ascii_digit());
    let number = text.parse().ok().filter(|_| is_digits)?;
    range.contains(&number).then_some(number)
}

fn month_length(year: i64, month: i64) -> i64 {
    let next = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    days(next.0, next.1, 1) - days(year, month, 1)
}

/// Days since a fixed one. A year starts in March here, so that a leap day is its last.
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month < 3 { year - 1 } else { year };
    let before = (153 * ((month + 9) % 12) + 2) / 5;
    year * 365 + year / 4 - year / 100 + year / 400 + before + day
}
