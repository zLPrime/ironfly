//! What each method makes of an element.

use crate::{
    date::{self, Date},
    hash,
    path::{around, is_in},
    rules::{Method, Rules, input},
};
use ironfly::{Element, Input};
use serde_json::Value;
use std::collections::HashSet;

/// What was done to a resource, in the order of its labels in Microsoft's tool.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Done {
    Redacted,
    Abstracted,
    Hashed,
    Perturbed,
    Substituted,
    Generalized,
}

/// The new text, or `None` to remove the value.
type New = (Option<String>, Done);

impl Rules {
    /// `None` if there is nothing to do. `days` is how far dates move.
    pub(crate) fn change(
        &self,
        method: &Method,
        path: &str,
        element: &Element,
        elements: &[(String, &Element)],
        days: i64,
        today: Date,
    ) -> Result<Option<New>, String> {
        let Some(text) = element.text() else {
            return Ok(None); // Only the elements inside it have values.
        };
        let redact = || self.redact(path, element, &text, elements, today);
        Ok(match method {
            Method::Keep | Method::Substitute(_) => None,
            Method::Redact => Some(redact()),
            Method::DateShift => match element.type_name() {
                "date" | "dateTime" | "instant" => match date::shift(element, days, today) {
                    Some(new) => Some((Some(new), Done::Perturbed)),
                    None => Some(redact()),
                },
                // It only names the extension, such as the birth time of a `birthDate`.
                _ if is_extension_url(path) => None,
                _ => return Err(format!("dateShift needs a date, unlike {path}")),
            },
            // Ironfly refuses a hash as a date, a number or a boolean.
            Method::CryptoHash => {
                let is_reference = element.name() == "reference" && element.type_name() == "string";
                let key = &self.crypto_hash_key;
                let hash = match is_reference {
                    true => hash::reference(&text, key),
                    false => hash::hmac(key.as_bytes(), text.as_bytes()),
                };
                Some((Some(hash), Done::Hashed))
            }
            Method::Generalize(cases) => {
                let number = element.as_i32();
                let number = number.ok_or(format!("generalize needs an integer, unlike {path}"))?;
                let case = cases.iter().find(|case| case.holds(number));
                Some((case.map(|case| case.result.to_string()), Done::Generalized))
            }
        })
    }

    /// Leaves nothing of a value, or the part of it that the parameters allow.
    fn redact(
        &self,
        path: &str,
        element: &Element,
        text: &str,
        elements: &[(String, &Element)],
        today: Date,
    ) -> New {
        let is_in_age = || {
            let outer = around(path).nth(1);
            elements
                .iter()
                .any(|(p, e)| Some(p.as_str()) == outer && e.type_name() == "Age")
        };
        let rest = match (element.name(), element.type_name()) {
            // Not an instant, which needs a time: https://hl7.org/fhir/R4/datatypes.html#instant
            (_, "date" | "dateTime") if self.leaves_years => date::year(element, today),
            ("value", "decimal") if self.leaves_ages && is_in_age() => {
                let is_up_to_89 = element.as_f64().is_some_and(|age| age <= 89.0);
                is_up_to_89.then(|| text.into())
            }
            ("postalCode", _) if self.leaves_zip_codes => {
                let is_restricted = self
                    .restricted_zip_codes
                    .iter()
                    .any(|r| text.starts_with(r));
                let start = if is_restricted { 0 } else { 3 };
                let hide =
                    |(i, c): (usize, char)| if i >= start && c.is_numeric() { '0' } else { c };
                let code = text.chars().enumerate().map(hide).collect();
                return (Some(code), Done::Abstracted);
            }
            _ => None,
        };
        (rest, Done::Redacted)
    }
}

/// `birthDate.extension[0].url`
fn is_extension_url(path: &str) -> bool {
    path.rsplit_once("xtension[")
        .is_some_and(|(_, rest)| rest.trim_start_matches(char::is_numeric) == "].url")
}

/// Replaces each element of `found`, but keeps what an earlier rule decided inside it.
pub fn substitute(
    new: &Value,
    elements: &[(String, &Element)],
    found: &HashSet<String>,
    decided: &HashSet<String>,
    redacted: &HashSet<String>,
) -> Result<Vec<(String, Option<Input>, Done)>, String> {
    if found.contains("") {
        return Err("substitute can't replace a whole resource".into());
    }
    let mut changes = Vec::new();
    for (path, element) in elements {
        let outermost = around(path).filter(|p| found.contains(*p)).last();
        let Some(outermost) = outermost.filter(|p| !is_in(decided, p)) else {
            continue;
        };
        let new = if path == outermost {
            // An object would only replace the metadata of a primitive.
            if new.is_object() && element.type_name().starts_with(char::is_lowercase) {
                return Err(format!("replaceWith doesn't fit {path}"));
            }
            Some(input(new)?)
        } else if is_in(decided, path) {
            match element.text() {
                Some(text) if !redacted.contains(path) => Some(text.into_owned().into()),
                _ => continue,
            }
        } else if new.is_object() {
            continue; // Gone with the old object.
        } else {
            None // The metadata of the old primitive.
        };
        changes.push((path.clone(), new, Done::Substituted));
    }
    Ok(changes)
}
