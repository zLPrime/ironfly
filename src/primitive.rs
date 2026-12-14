//! The primitive types and their formats: https://hl7.org/fhir/R4/datatypes.html#primitive

use crate::json::{Json, Kind};
use std::ops::RangeInclusive;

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
            no_spaces(text) && !uuid.contains(|c: char| c.is_ascii_uppercase())
        }
        "id" => {
            let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '.';
            text.len() <= 64 && text.chars().all(allowed)
        }
        "date" => date(text),
        "dateTime" => date(text) || instant(text),
        "instant" => instant(text),
        "time" => time(text),
        "oid" => oid(text),
        "uuid" => uuid(text),
        // Its XHTML rules are invariants, which are validation.
        "xhtml" => true,
        _ => text.chars().count() <= 1024 * 1024,
    }
}

fn no_spaces(text: &str) -> bool {
    !text.contains(char::is_whitespace)
}

/// R4's regex omits `/`, but the text asks for RFC 4648, which has it.
fn base64(text: &str) -> bool {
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

/// `urn:uuid:c757873d-ec9a-4326-a141-556f43239520`, in lower case.
fn uuid(text: &str) -> bool {
    let Some(hex) = text.strip_prefix("urn:uuid:") else {
        return false;
    };
    let lengths: Vec<_> = hex.split('-').map(str::len).collect();
    let is_hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    lengths == [8, 4, 4, 4, 12] && hex.bytes().all(|b| b == b'-' || is_hex(b))
}

/// `2015`, `2015-02` or `2015-02-07`.
fn date(text: &str) -> bool {
    let parts: Vec<_> = text.split('-').collect();
    let (year, month, day) = match parts.as_slice() {
        [year] => (*year, "01", "01"),
        [year, month] => (*year, *month, "01"),
        [year, month, day] => (*year, *month, *day),
        _ => return false,
    };
    let Some(year) = number(year, 4, 1..=9999) else {
        return false;
    };
    let is_leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match number(month, 2, 1..=12) {
        Some(2) if is_leap => 29,
        Some(2) => 28,
        Some(4 | 6 | 9 | 11) => 30,
        Some(_) => 31,
        None => return false,
    };
    number(day, 2, 1..=days).is_some()
}

/// `2015-02-07T13:28:17.239+02:00`, with or without the fraction.
fn instant(text: &str) -> bool {
    let Some((day, rest)) = text.split_once('T') else {
        return false;
    };
    let (clock, zone) = match (rest.strip_suffix('Z'), rest.rsplit_once(['+', '-'])) {
        (Some(clock), _) => (clock, "00:00"),
        (None, Some(split)) => split,
        (None, None) => return false,
    };
    let is_zone = zone.split_once(':').is_some_and(|(hour, minute)| {
        number(hour, 2, 0..=13).is_some() && number(minute, 2, 0..=59).is_some()
    });
    day.len() == 10 && date(day) && time(clock) && (is_zone || zone == "14:00")
}

/// `13:28:17.239`, with or without the fraction. 60 seconds is a leap second.
fn time(text: &str) -> bool {
    let (clock, fraction) = text.split_once('.').unwrap_or((text, "0"));
    let parts: Vec<_> = clock.split(':').collect();
    let [hour, minute, second] = parts.as_slice() else {
        return false;
    };
    number(hour, 2, 0..=23).is_some()
        && number(minute, 2, 0..=59).is_some()
        && number(second, 2, 0..=60).is_some()
        && !fraction.is_empty()
        && fraction.bytes().all(|b| b.is_ascii_digit())
}

fn number(text: &str, digits: usize, range: RangeInclusive<u32>) -> Option<u32> {
    let is_digits = text.len() == digits && text.bytes().all(|b| b.is_ascii_digit());
    let number = text.parse().ok().filter(|_| is_digits)?;
    range.contains(&number).then_some(number)
}
