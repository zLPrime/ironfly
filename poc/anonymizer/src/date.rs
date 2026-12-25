//! Moves dates, and tells which are over 89 years ago.

use ironfly::Element;

/// Year, month and day.
pub type Date = (i64, i64, i64);

/// From -50 to 50, as Microsoft's tool computes it.
pub fn shift_days(id: &str, key: &str) -> i64 {
    let bytes = id.bytes().chain(key.bytes());
    bytes.fold(0, |days, byte| (days * 131 + i64::from(byte)) % 101) - 50
}

/// `None` without a day, or if it is over 89 years ago. A time becomes 0, but keeps its offset.
pub fn shift(element: &Element, days: i64, today: Date) -> Option<String> {
    year(element, today)?;
    let date = element.as_date_time()?;
    let day = (date.year.into(), date.month?.into(), date.day?.into());
    let (year, month, day) = add(day, days);
    let date = format!("{year:04}-{month:02}-{day:02}");
    let text = element.text()?;
    let Some((_, time)) = text.split_once('T') else {
        return Some(date);
    };
    let (clock, offset) = time.split_at_checked(time.find(['Z', '+', '-'])?)?;
    let clock = clock.replace(|c: char| c.is_ascii_digit(), "0");
    Some(format!("{date}T{clock}{offset}"))
}

/// `None` if it is over 89 years ago. A date without a month or day counts as the first one.
pub fn year(element: &Element, today: Date) -> Option<String> {
    let date = element.as_date_time()?;
    let year = i64::from(date.year);
    let birthday = (date.month.unwrap_or(1).into(), date.day.unwrap_or(1).into());
    let had_birthday = (today.1, today.2) >= birthday;
    let age = today.0 - year - i64::from(!had_birthday);
    (age <= 89).then(|| format!("{year:04}"))
}

/// The date this many days later, or earlier if negative.
pub fn add((mut year, mut month, mut day): Date, days: i64) -> Date {
    for _ in 0..days.abs() {
        day += days.signum();
        if day == 0 {
            month -= 1;
            if month == 0 {
                (year, month) = (year - 1, 12);
            }
            day = days_in(year, month);
        } else if day > days_in(year, month) {
            (month, day) = (month + 1, 1);
            if month == 13 {
                (year, month) = (year + 1, 1);
            }
        }
    }
    (year, month, day)
}

fn days_in(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[test]
fn days_are_counted_over_months_and_leap_years() {
    for (from, days, to) in [
        ((1970, 1, 1), 20812, (2026, 12, 25)),
        ((2026, 12, 25), -20812, (1970, 1, 1)),
        ((2000, 2, 28), 1, (2000, 2, 29)),
        ((1900, 2, 28), 1, (1900, 3, 1)),
        ((2024, 3, 1), -1, (2024, 2, 29)),
        ((2023, 12, 31), 1, (2024, 1, 1)),
    ] {
        assert_eq!(add(from, days), to);
    }
}
