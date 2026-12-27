//! Compares numbers exactly.

use std::cmp::Ordering;

/// `digits` × 10^`exponent`: `75.50` is 7550 and -2.
pub struct Number {
    is_negative: bool,
    /// Without zeros at the start, so none for 0.
    digits: String,
    /// Wide enough that adding the number of digits can't overflow.
    exponent: i128,
}

impl Number {
    /// A decimal of R4 or an integer. `None` if it is neither, or its exponent is over 19 digits.
    pub fn read(text: &str) -> Option<Number> {
        let (number, exponent) = match text.split_once(['e', 'E']) {
            Some((number, exponent)) => (number, exponent.parse::<i64>().ok()?),
            None => (text, 0),
        };
        let unsigned = number.strip_prefix('-').unwrap_or(number);
        let (whole, fraction) = match unsigned.split_once('.') {
            Some((whole, fraction)) => (whole, Some(fraction)),
            None => (unsigned, None),
        };
        let is_digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        let has_zero = whole.len() > 1 && whole.starts_with('0');
        if !is_digits(whole) || has_zero || !fraction.is_none_or(is_digits) {
            return None;
        }
        let fraction = fraction.unwrap_or_default();
        let digits = format!("{whole}{fraction}");
        let digits = digits.trim_start_matches('0');
        Some(Number {
            is_negative: number.starts_with('-') && !digits.is_empty(),
            digits: digits.into(),
            exponent: i128::from(exponent) - fraction.len() as i128,
        })
    }

    pub fn compare(&self, other: &Number) -> Ordering {
        // Where the first digit is, then the digits, which sort as text without zeros at the end.
        let size = |n: &Number| match n.digits.is_empty() {
            true => None,
            false => Some(n.digits.len() as i128 + n.exponent),
        };
        let digits = |n: &Number| n.digits.trim_end_matches('0').to_string();
        let sizes = (size(self), digits(self)).cmp(&(size(other), digits(other)));
        match (self.is_negative, other.is_negative) {
            (false, false) => sizes,
            (true, true) => sizes.reverse(),
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
        }
    }
}
