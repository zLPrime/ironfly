//! Moves dates, and tells which are over 89 years ago. The texts are valid dates already: Ironfly parsed them.

/// From -50 to 50, as Microsoft's tool computes it.
pub fn shift_days(id: &str, key: &str) -> i64 {
    let bytes = id.bytes().chain(key.bytes());
    bytes.fold(0, |days, byte| (days * 131 + i64::from(byte)) % 101) - 50
}

/// `None` without a day, or if it is over 89 years ago. A time becomes 0, but keeps its offset.
pub fn shift(text: &str, days: i64, today: i64) -> Option<String> {
    let (date, time) = match text.split_once('T') {
        Some((date, time)) => (date, Some(time)),
        None => (text, None),
    };
    let [year, month, day] = numbers(date)[..] else {
        return None;
    };
    year_if_recent(date, today)?;
    let (year, month, day) = from_days(to_days(year, month, day) + days);
    let date = format!("{year:04}-{month:02}-{day:02}");
    let Some(time) = time else {
        return Some(date);
    };
    let (clock, offset) = time.split_at_checked(time.find(['Z', '+', '-'])?)?;
    let clock = clock.replace(|c: char| c.is_ascii_digit(), "0");
    Some(format!("{date}T{clock}{offset}"))
}

/// `None` if it is over 89 years ago.
pub fn year(text: &str, today: i64) -> Option<String> {
    let date = text.split('T').next()?;
    year_if_recent(date, today).map(|year| format!("{year:04}"))
}

/// A date without a month or day counts as the first one.
fn year_if_recent(date: &str, today: i64) -> Option<i64> {
    let numbers = numbers(date);
    let get = |i: usize| numbers.get(i).copied();
    let (year, month, day) = (get(0)?, get(1).unwrap_or(1), get(2).unwrap_or(1));
    let (this_year, this_month, today) = from_days(today);
    let had_birthday = (this_month, today) >= (month, day);
    let age = this_year - year - i64::from(!had_birthday);
    (age <= 89).then_some(year)
}

fn numbers(date: &str) -> Vec<i64> {
    date.split('-').filter_map(|n| n.parse().ok()).collect()
}

// Both count years from March, so that a leap day comes last:
// https://howardhinnant.github.io/date_algorithms.html

/// Days since 1970-01-01.
fn to_days(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    year * 365 + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + day_of_year
        - 719_468
}

fn from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day = days.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    (year + era * 400 + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_counted_one_by_one() {
        assert_eq!(from_days(0), (1970, 1, 1));
        assert_eq!(from_days(20812), (2026, 12, 25));
        for day in -800_000..800_000 {
            let (y, m, d) = from_days(day);
            assert_eq!(to_days(y, m, d), day);
            let next = from_days(day + 1);
            assert!(next == (y, m, d + 1) || next.2 == 1 && next > (y, m, d));
        }
    }
}
