//! Compares dates, as Ironfly's API can't yet: see `docs/api-requests.md`.

use ironfly::{DateTime, Element, Time};
use std::cmp::Ordering;

/// `None` if it depends on how they are read: `2012` is before, in and after `2012-03`.
pub fn compare(a: &Element, b: &Element) -> Option<Ordering> {
    let (a, b) = (a.as_date_time()?, b.as_date_time()?);
    if let (Some(at), Some(bt)) = (a.time, b.time) {
        return Some(moment(&a, &at)?.cmp(&moment(&b, &bt)?));
    }
    let parts = |d: &DateTime| [Some(d.year), d.month.map(u16::from), d.day.map(u16::from)];
    for pair in parts(&a).into_iter().zip(parts(&b)) {
        match pair {
            (Some(a), Some(b)) if a != b => return Some(a.cmp(&b)),
            (Some(_), Some(_)) => {}
            (None, None) => break,
            _ => return None,
        }
    }
    (a.time.is_none() && b.time.is_none()).then_some(Ordering::Equal)
}

/// Seconds in UTC, and their fraction, which sorts as text without its last zeros.
fn moment<'a>(date: &DateTime, time: &Time<'a>) -> Option<(i64, &'a str)> {
    let day = days(date.year.into(), date.month?.into(), date.day?.into());
    let minutes = i64::from(time.hour) * 60 + i64::from(time.minute) - i64::from(time.offset?);
    let seconds = (day * 24 * 60 + minutes) * 60 + i64::from(time.second);
    Some((seconds, time.fraction.trim_end_matches('0')))
}

/// Days since a fixed one. A year starts in March here, so that a leap day is its last.
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month < 3 { year - 1 } else { year };
    let before = (153 * ((month + 9) % 12) + 2) / 5;
    year * 365 + year / 4 - year / 100 + year / 400 + before + day
}

#[test]
fn days_follow_each_other() {
    for (a, b) in [
        ((2000, 2, 28), (2000, 2, 29)),
        ((2000, 2, 29), (2000, 3, 1)),
        ((1900, 2, 28), (1900, 3, 1)),
        ((2023, 12, 31), (2024, 1, 1)),
        ((2024, 7, 31), (2024, 8, 1)),
    ] {
        assert_eq!(days(a.0, a.1, a.2) + 1, days(b.0, b.1, b.2), "{a:?}");
    }
}
