// `typed/src/lib.rs` tests its examples, as some need that crate.
#![cfg_attr(not(doctest), doc = include_str!("../README.md"))]

mod edit;
mod input;
mod json;
mod meta;
mod model;
mod parser;
mod primitive;
mod read;
mod terminology;
mod validate;

pub use input::{Input, Object};
pub use model::{Element, Resource};
pub use parser::parse;
pub use primitive::{DateTime, Time};
pub use terminology::{Answer, Question};

use std::fmt;

/// What is wrong with the input, and where.
///
/// ```
/// let json = r#"{"resourceType":"Patient","name":[{"given":["Peter",5]}]}"#;
/// let errors = ironfly::parse(json).unwrap_err();
/// assert_eq!(errors[0].category, ironfly::Category::InvalidType);
/// assert_eq!(errors[0].path, "Patient.name[0].given[1]");
/// ```
#[derive(Debug)]
pub struct Error {
    /// The kind of mistake.
    pub category: Category,
    /// The element, with items counted from 0. Empty if the whole text is wrong.
    pub path: String,
    /// The reason, for people, such as `not a valid date`.
    pub message: String,
}

/// The kind of mistake in an [`Error`]. It prints as in `docs/spec.md`, such as `UNKNOWN_ELEMENT`.
///
/// ```
/// use ironfly::Category;
///
/// let errors = ironfly::parse(r#"{"resourceType":"Patient","age":40}"#).unwrap_err();
/// assert_eq!(errors[0].category, Category::UnknownElement);
/// assert_eq!(errors[0].category.to_string(), "UNKNOWN_ELEMENT");
/// ```
///
/// A new one breaks a `match` over all of them, so that none is missed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    /// Bad syntax.
    MalformedJson,
    /// `"active": true, "active": true`.
    DuplicateKey,
    /// Nesting over 100 levels, or over another limit.
    TooLarge,
    /// No `resourceType`.
    MissingResourceType,
    /// `"resourceType": "Patients"`.
    UnknownResource,
    /// `favouriteColour` on Patient.
    UnknownElement,
    /// `"active": "true"`, or `"contained": ["x"]`.
    InvalidType,
    /// `"name": [{}]`, or `"name": []`.
    EmptyElement,
    /// `valueAddress` on Observation, or `value` without a type.
    InvalidChoice,
    /// `valueString` and `valueInteger` together.
    MultipleChoices,
    /// An array for `birthDate`, or an object for `name`.
    InvalidCardinality,
    /// Two `given`, but one `_given`.
    MetadataMismatch,
    /// `"birthDate": "yesterday"`.
    InvalidPrimitive,
    /// No `url`, or `"url": "race"` outside a complex extension.
    InvalidExtension,
    /// `name[0].family` on a Patient without names, or `add` on `birthDate`.
    InvalidPath,
    /// No `status` on Observation.
    MissingElement,
    /// A Medication as the `subject` of an Observation.
    InvalidReference,
    /// `"gender": "M"`, or a code LOINC doesn't have.
    InvalidCode,
    /// A hospital's own code: [`Resource::validate_with`] got [`Answer::Unknown`] about it.
    UncheckedCode,
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Category::MalformedJson => "MALFORMED_JSON",
            Category::DuplicateKey => "DUPLICATE_KEY",
            Category::TooLarge => "TOO_LARGE",
            Category::MissingResourceType => "MISSING_RESOURCE_TYPE",
            Category::UnknownResource => "UNKNOWN_RESOURCE",
            Category::UnknownElement => "UNKNOWN_ELEMENT",
            Category::InvalidType => "INVALID_TYPE",
            Category::EmptyElement => "EMPTY_ELEMENT",
            Category::InvalidChoice => "INVALID_CHOICE",
            Category::MultipleChoices => "MULTIPLE_CHOICES",
            Category::InvalidCardinality => "INVALID_CARDINALITY",
            Category::MetadataMismatch => "METADATA_MISMATCH",
            Category::InvalidPrimitive => "INVALID_PRIMITIVE",
            Category::InvalidExtension => "INVALID_EXTENSION",
            Category::InvalidPath => "INVALID_PATH",
            Category::MissingElement => "MISSING_ELEMENT",
            Category::InvalidReference => "INVALID_REFERENCE",
            Category::InvalidCode => "INVALID_CODE",
            Category::UncheckedCode => "UNCHECKED_CODE",
        })
    }
}
