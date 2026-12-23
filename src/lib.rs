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
mod validate;

pub use input::{Input, Object};
pub use model::{Element, Resource};
pub use parser::parse;
pub use primitive::{DateTime, Time};

/// What is wrong with the input, and where.
///
/// ```
/// let json = r#"{"resourceType":"Patient","name":[{"given":["Peter",5]}]}"#;
/// let errors = ironfly::parse(json).unwrap_err();
/// assert_eq!(errors[0].category, "INVALID_TYPE");
/// assert_eq!(errors[0].path, "Patient.name[0].given[1]");
/// ```
#[derive(Debug)]
pub struct Error {
    /// The kind of mistake, such as `UNKNOWN_ELEMENT`. `docs/spec.md` lists them all.
    pub category: &'static str,
    /// The element, with items counted from 0. Empty if the whole text is wrong.
    pub path: String,
    /// The reason, for people, such as `not a valid date`.
    pub message: String,
}
