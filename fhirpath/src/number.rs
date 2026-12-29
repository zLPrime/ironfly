//! Compares numbers and calculates with them, exactly.

use crate::parser::Operator;
use std::cmp::Ordering;

/// `digits` × 10^`exponent`: `75.50` is 7550 and -2.
pub struct Number {
    is_negative: bool,
    /// Without zeros at the start, so none for 0.
    digits: String,
    /// Wide enough that adding the number of digits can't overflow.
    exponent: i128,
}

/// The most digits of a result, written out. `u128` holds any number of so many.
const MOST_DIGITS: u32 = 38;
/// Of a division that doesn't end, and the most places of a boundary: <https://hl7.org/fhirpath/N1/#decimal>.
const ROUNDED_DIGITS: u32 = 28;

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

    /// Half of the last digit lower or higher, then rounded outward: `1.587` is from 1.5865 to 1.5875.
    /// `None` if it can't have so many places, or needs over 38 digits before it is rounded.
    pub fn boundary(&self, is_high: bool, places: i32) -> Option<String> {
        let places = u32::try_from(places).ok()?;
        let half = Number {
            is_negative: !is_high,
            digits: "5".into(),
            exponent: self.exponent - 1,
        };
        let bound = Number::read(&add(self, &half)?)?;
        let (mut value, own) = bound.fixed()?;
        let missing = i64::from(places) - own;
        let unit = 10_u128.checked_pow(missing.unsigned_abs().try_into().ok()?)?;
        if missing >= 0 {
            value = value.checked_mul(unit)?;
        } else {
            let is_outward = bound.is_negative != is_high;
            value = value / unit + u128::from(is_outward && value % unit != 0);
        }
        let fits = places <= ROUNDED_DIGITS && digits(value) <= MOST_DIGITS;
        write(bound.is_negative, value, places.into()).filter(|_| fits)
    }

    /// 7550 and 2 places after the point. `None` if it has over 38 digits, written out.
    fn fixed(&self) -> Option<(u128, i64)> {
        if self.digits.is_empty() {
            let places = u32::try_from(-self.exponent).unwrap_or(0);
            return Some((0, places.min(MOST_DIGITS).into()));
        }
        let places = u32::try_from(-self.exponent.min(0)).ok()?;
        let zeros = 10_u128.checked_pow(self.exponent.max(0).try_into().ok()?)?;
        let value = self.digits.parse::<u128>().ok()?.checked_mul(zeros)?;
        (digits(value).max(places) <= MOST_DIGITS).then_some((value, places.into()))
    }

    /// `1.50` as `1.5`.
    fn without_zeros(&self) -> Number {
        let digits = self.digits.trim_end_matches('0');
        Number {
            is_negative: self.is_negative,
            digits: digits.into(),
            exponent: match digits {
                "" => 0,
                _ => self.exponent + (self.digits.len() - digits.len()) as i128,
            },
        }
    }
}

/// `a operator b`, as text. `None` if one of them or the result has over 38 digits, written out,
/// and for a division by zero: <https://hl7.org/fhirpath/N1/#math-2>.
pub fn calculate(a: &Number, operator: Operator, b: &Number) -> Option<String> {
    let (short_a, short_b) = (a.without_zeros(), b.without_zeros());
    let is_negative = a.is_negative != b.is_negative;
    // `1.50 + 1` keeps its zero, unless there is no room for it.
    match operator {
        Operator::Divide => divide(is_negative, short_a.fixed()?, short_b.fixed()?),
        Operator::Multiply => {
            let full = || {
                let ((x, x_places), (y, y_places)) = (a.fixed()?, b.fixed()?);
                Some((x.checked_mul(y)?, x_places + y_places))
            };
            let short = || multiply(short_a.fixed()?, short_b.fixed()?);
            let (product, places) = full().or_else(short)?;
            write(is_negative, product, places)
        }
        Operator::Subtract => {
            let flip = |b: &Number| Number {
                is_negative: !b.is_negative,
                digits: b.digits.clone(),
                exponent: b.exponent,
            };
            add(a, &flip(b)).or_else(|| add(&short_a, &flip(&short_b)))
        }
        _ => add(a, b).or_else(|| add(&short_a, &short_b)),
    }
}

fn add(a: &Number, b: &Number) -> Option<String> {
    let ((x, x_places), (y, y_places)) = (a.fixed()?, b.fixed()?);
    let places = x_places.max(y_places);
    // Twice the largest result fits, so if this overflows, the result has too many digits as well.
    let scale = |value: u128, own: i64| {
        let zeros = 10_u128.checked_pow((places - own).try_into().ok()?)?;
        value.checked_mul(zeros)
    };
    let (x, y) = (scale(x, x_places)?, scale(y, y_places)?);
    match (a.is_negative == b.is_negative, x > y) {
        (true, _) => write(a.is_negative, x.checked_add(y)?, places),
        (false, true) => write(a.is_negative, x - y, places),
        (false, false) => write(b.is_negative, y - x, places),
    }
}

/// Without zeros at the end, so that only a product with too many digits overflows.
fn multiply((mut a, a_places): (u128, i64), (mut b, b_places): (u128, i64)) -> Option<(u128, i64)> {
    let mut places = a_places + b_places;
    for (x, y) in [(10, 1), (1, 10), (2, 5), (5, 2)] {
        while a != 0 && b != 0 && a % x == 0 && b % y == 0 {
            a /= x;
            b /= y;
            places -= 1;
        }
    }
    Some((a.checked_mul(b)?, places))
}

fn divide(
    is_negative: bool,
    (dividend, a_places): (u128, i64),
    (divisor, b_places): (u128, i64),
) -> Option<String> {
    let mut result = dividend.checked_div(divisor)?;
    let mut rest = dividend % divisor;
    let mut places = a_places - b_places;
    while rest != 0 && digits(result) < MOST_DIGITS {
        // The next digit is `rest * 10 / divisor`, but that could be too large for `u128`.
        let (step, mut digit) = (rest, 0);
        rest = 0;
        for _ in 0..10 {
            rest += step;
            if rest >= divisor {
                rest -= divisor;
                digit += 1;
            }
        }
        result = result * 10 + digit;
        places += 1;
    }
    let too_many = places - i64::from(MOST_DIGITS);
    if rest != 0 || too_many > 0 {
        let dropped = too_many.max(i64::from(digits(result)) - i64::from(ROUNDED_DIGITS));
        let unit = 10_u128.checked_pow(dropped.try_into().ok()?)?;
        result = result / unit + u128::from(result % unit >= unit / 2);
        places -= dropped;
        if result == 0 {
            return None;
        }
    }
    while places > 0 && result % 10 == 0 {
        result /= 10;
        places -= 1;
    }
    write(is_negative, result, places)
}

fn digits(number: u128) -> u32 {
    number.checked_ilog10().map_or(0, |log| log + 1)
}

/// 7550 with 2 places is `75.50`, and with -1 it is `75500`. 0 has no sign.
fn write(is_negative: bool, mut value: u128, mut places: i64) -> Option<String> {
    while places < 0 {
        value = value.checked_mul(10)?;
        places += 1;
    }
    let is_long = |value, places| i64::from(digits(value)).max(places) > MOST_DIGITS.into();
    while is_long(value, places) && places > 0 && value.is_multiple_of(10) {
        value /= 10;
        places -= 1;
    }
    if is_long(value, places) {
        return None;
    }
    let places = usize::try_from(places).ok()?;
    let digits = format!("{value:0>0$}", places + 1);
    let (whole, fraction) = digits.split_at_checked(digits.len() - places)?;
    let sign = if is_negative && value != 0 { "-" } else { "" };
    let point = if places > 0 { "." } else { "" };
    Some(format!("{sign}{whole}{point}{fraction}"))
}

/// Of a number's text: `1.50` is `-1.50`, but 0 has no sign.
pub fn negate(text: &str) -> String {
    match text.strip_prefix('-') {
        Some(positive) => positive.into(),
        None if Number::read(text).is_some_and(|n| n.digits.is_empty()) => text.into(),
        None => format!("-{text}"),
    }
}
