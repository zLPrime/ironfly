//! A FHIR R4 JSON parser and resource model.

mod json;
mod meta;
mod model;
mod parser;
mod primitive;

pub use model::Resource;
pub use parser::parse;

/// Where and why parsing stopped.
#[derive(Debug)]
pub struct Error {
    pub category: &'static str,
    pub path: String,
    pub message: String,
}
