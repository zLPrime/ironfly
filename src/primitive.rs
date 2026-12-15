//! The primitive types and their formats: <https://hl7.org/fhir/R4/datatypes.html#primitive>

use crate::json::{Json, Kind};
use std::{ops::RangeInclusive, str::FromStr};

/// Whether the JSON has the right type, or `None` if `type_name` isn't a primitive type.
pub fn fits(type_name: &str, kind: &Kind) -> Option<bool> {
    Some(match type_name {
        "boolean" => matches!(kind, Kind::Boolean),
        "decimal" | "integer" | "positiveInt" | "unsignedInt" => matches!(kind, Kind::Number),
        "base64Binary" | "canonical" | "code" | "date" | "dateTime" | "id" | "instant"
        | "markdown" | "oid" | "string" | "time" | "uri" | "url" | "uuid" | "xhtml" => {
            matches!(kind, Kind::String(_))
        }
        _ => return None,
    })
}

/// Whether JSON of the right type has the right format.
pub fn is_valid(type_name: &str, json: &Json) -> bool {
    match &json.kind {
        Kind::String(text) => !text.is_empty() && is_valid_string(type_name, text),
        Kind::Number if type_name != "decimal" => {
            json.text.parse().is_ok_and(|n: i32| match type_name {
                "unsignedInt" => n >= 0,
                "positiveInt" => n > 0,
                _ => true,
            })
        }
        _ => true,
    }
}

fn is_valid_string(type_name: &str, text: &str) -> bool {
    match type_name {
        "base64Binary" => base64(text),
        // Only single spaces, and only inside.
        "code" => text
            .split(' ')
            .all(|word| !word.is_empty() && no_spaces(word)),
        // "UUIDs in URIs SHALL also be represented in lowercase": https://hl7.org/fhir/R4/datatypes.html#id
        "canonical" | "uri" | "url" => {
            let uuid = text.strip_prefix("urn:uuid:").unwrap_or_default();
            // A version, query or fragment may follow the UUID, and can have capitals.
            let uuid = uuid.split(['|', '?', '#']).next().unwrap_or_default();
            no_spaces(text) && !has_upper_case(uuid)
        }
        // "UUIDs SHALL be sent using lowercase letters": https://hl7.org/fhir/R4/datatypes.html#id
        "id" => {
            let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '.';
            let is_upper_case_uuid = has_upper_case(text) && is_uuid(&text.to_ascii_lowercase());
            text.len() <= 64 && text.chars().all(allowed) && !is_upper_case_uuid
        }
        "date" | "dateTime" | "instant" => date_time(type_name, text).is_some(),
        "time" => time(text).is_some(),
        "oid" => oid(text),
        "uuid" => text.strip_prefix("urn:uuid:").is_some_and(is_uuid),
        // "SHALL NOT contain Unicode character points below 32", except tabs and line breaks. For a string, it's SHOULD:
        // https://hl7.org/fhir/R4/datatypes.html#markdown
        "markdown" if text.contains(|c| c < ' ' && !matches!(c, '\t' | '\r' | '\n')) => false,
        // Its XHTML rules are invariants, which are validation.
        "xhtml" => true,
        _ => text.chars().count() <= 1024 * 1024,
    }
}

fn no_spaces(text: &str) -> bool {
    !text.contains(char::is_whitespace)
}

/// `http` in `http://example.org`, or `None` for a relative URL: https://www.rfc-editor.org/rfc/rfc3986#section-3.1
pub fn scheme(uri: &str) -> Option<&str> {
    let (scheme, _) = uri.split_once(':')?;
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.');
    (scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(allowed))
        .then_some(scheme)
}

fn has_upper_case(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_uppercase())
}

/// R4's regex omits `/`, but the text asks for RFC 4648, which has it.
/// The regex also allows outer spaces, but "primitive types other than string SHALL NOT have" them:
/// https://hl7.org/fhir/R4/datatypes.html#representations
fn base64(text: &str) -> bool {
    if text.trim() != text {
        return false;
    }
    let text = text.replace([' ', '\t', '\r', '\n'], "");
    let unpadded = text
        .strip_suffix("==")
        .or(text.strip_suffix('='))
        .unwrap_or(&text);
    let allowed = |c: char| c.is_ascii_alphanumeric() || c == '+' || c == '/';
    !text.is_empty() && text.len().is_multiple_of(4) && unpadded.chars().all(allowed)
}

/// `urn:oid:2.16.840.1`: the first number is 0, 1 or 2, and none has a leading zero.
fn oid(text: &str) -> bool {
    let Some(numbers) = text.strip_prefix("urn:oid:") else {
        return false;
    };
    let numbers: Vec<_> = numbers.split('.').collect();
    let is_number = |n: &&str| {
        !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && (*n == "0" || !n.starts_with('0'))
    };
    numbers.len() > 1
        && matches!(numbers.first(), Some(&("0" | "1" | "2")))
        && numbers.iter().all(is_number)
}

/// `c757873d-ec9a-4326-a141-556f43239520`, in lower case.
fn is_uuid(hex: &str) -> bool {
    let lengths: Vec<_> = hex.split('-').map(str::len).collect();
    let is_hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    lengths == [8, 4, 4, 4, 12] && hex.bytes().all(|b| b == b'-' || is_hex(b))
}

/// A `date`, `dateTime` or `instant`, only as precise as its text: `1974-12` has no day.
///
/// ```
/// let patient = ironfly::parse(r#"{"resourceType":"Patient","birthDate":"1974-12"}"#).unwrap();
/// let date = patient.get("birthDate").unwrap().as_date_time().unwrap();
/// assert_eq!((date.year, date.month, date.day), (1974, Some(12), None));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime<'a> {
    /// Such as 1974.
    pub year: u16,
    /// From 1 to 12.
    pub month: Option<u8>,
    /// From 1 to 31.
    pub day: Option<u8>,
    /// Always has an offset here.
    pub time: Option<Time<'a>>,
}

/// `09:30:10.250+01:00` has the fraction `250` and the offset `Some(60)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time<'a> {
    /// From 0 to 23.
    pub hour: u8,
    /// From 0 to 59.
    pub minute: u8,
    /// 60 is a leap second.
    pub second: u8,
    /// The digits after the point, or empty.
    pub fraction: &'a str,
    /// Minutes from UTC: `Some(0)` for `Z`. `None` for a `time`, which has no zone.
    pub offset: Option<i16>,
}

/// The date of a `date`, `dateTime` or `instant`, if `text` has that type's format.
pub fn date_time<'a>(type_name: &str, text: &'a str) -> Option<DateTime<'a>> {
    match type_name {
        "date" => date(text),
        "dateTime" => date(text).or_else(|| instant(text)),
        "instant" => instant(text),
        _ => None,
    }
}

/// `2015`, `2015-02` or `2015-02-07`.
fn date(text: &str) -> Option<DateTime<'_>> {
    let parts: Vec<_> = text.split('-').collect();
    let (year, month, day) = match parts.as_slice() {
        [year] => (*year, None, None),
        [year, month] => (*year, Some(*month), None),
        [year, month, day] => (*year, Some(*month), Some(*day)),
        _ => return None,
    };
    let year: u16 = number(year, 4, 1..=9999)?;
    let month = match month {
        Some(month) => Some(number(month, 2, 1..=12)?),
        None => None,
    };
    let is_leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        Some(2) if is_leap => 29,
        Some(2) => 28,
        Some(4 | 6 | 9 | 11) => 30,
        _ => 31,
    };
    let day = match day {
        Some(day) => Some(number(day, 2, 1..=days)?),
        None => None,
    };
    Some(DateTime {
        year,
        month,
        day,
        time: None,
    })
}

/// `2015-02-07T13:28:17.239+02:00`, with or without the fraction.
fn instant(text: &str) -> Option<DateTime<'_>> {
    let (day, rest) = text.split_once('T')?;
    let (clock, offset) = match rest.strip_suffix('Z') {
        Some(clock) => (clock, 0),
        None => {
            let (clock, zone) = rest.split_at_checked(rest.rfind(['+', '-'])?)?;
            (clock, offset(zone)?)
        }
    };
    let date = date(day).filter(|_| day.len() == 10)?;
    let time = Time {
        offset: Some(offset),
        ..time(clock)?
    };
    Some(DateTime {
        time: Some(time),
        ..date
    })
}

/// `+02:00` is 120 minutes. 14 hours is the most.
fn offset(zone: &str) -> Option<i16> {
    let (sign, zone) = match zone.strip_prefix('+') {
        Some(zone) => (1, zone),
        None => (-1, zone.strip_prefix('-')?),
    };
    let (hour, minute) = zone.split_once(':')?;
    let minutes = number::<i16>(hour, 2, 0..=14)? * 60 + number::<i16>(minute, 2, 0..=59)?;
    (minutes <= 14 * 60).then_some(sign * minutes)
}

/// `13:28:17.239`, with or without the fraction.
pub fn time(text: &str) -> Option<Time<'_>> {
    let (clock, fraction) = match text.split_once('.') {
        Some((clock, fraction)) => (clock, Some(fraction)),
        None => (text, None),
    };
    let is_digits = |f: &&str| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit());
    let fraction = match fraction {
        Some(fraction) => Some(fraction).filter(is_digits)?,
        None => "",
    };
    let parts: Vec<_> = clock.split(':').collect();
    let [hour, minute, second] = parts.as_slice() else {
        return None;
    };
    Some(Time {
        hour: number(hour, 2, 0..=23)?,
        minute: number(minute, 2, 0..=59)?,
        second: number(second, 2, 0..=60)?,
        fraction,
        offset: None,
    })
}

fn number<T: FromStr + PartialOrd>(
    text: &str,
    digits: usize,
    range: RangeInclusive<T>,
) -> Option<T> {
    let is_digits = text.len() == digits && text.bytes().all(|b| b.is_ascii_digit());
    let number = text.parse().ok().filter(|_| is_digits)?;
    range.contains(&number).then_some(number)
}
