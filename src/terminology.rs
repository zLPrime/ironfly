//! What `validate_with` asks about codes R4 doesn't list.

use crate::model::Element;
use std::borrow::Cow;

/// Whether a code system has a code or, with a `value_set`, whether that has it.
///
/// The fields are the parameters of a server's `ValueSet/$validate-code`,
/// or without a value set, of `CodeSystem/$validate-code`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Question {
    /// Its URL, such as `http://hl7.org/fhir/ValueSet/mimetypes`.
    pub value_set: Option<String>,
    /// The URL of the code system, such as `http://loinc.org`.
    pub system: String,
    /// The version of the code system, if the resource names one, such as `2.62`.
    pub version: Option<String>,
    /// Such as `29463-7`.
    pub code: String,
}

/// The answer to a [`Question`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// It has the code.
    Valid,
    /// It doesn't. The text says why, for the error's message.
    Invalid(String),
    /// The server doesn't know the code system, such as a hospital's own.
    ///
    /// Not for a server that failed: who accepts unknown codes would then accept every code.
    /// Keep the failure in a variable, and look at it after `validate_with`.
    Unknown,
}

impl Question {
    /// About a Coding or Quantity. `None` if its `system` or `code` is missing.
    pub(crate) fn about(element: &Element, value_set: Option<&str>) -> Option<Question> {
        let text = |name| {
            let text = element.get(name).and_then(Element::text);
            text.map(Cow::into_owned)
        };
        Some(Question {
            value_set: value_set.map(Into::into),
            system: text("system")?,
            version: text("version"),
            code: text("code")?,
        })
    }
}
