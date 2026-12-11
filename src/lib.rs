//! A FHIR R4 JSON parser and resource model.

use std::fmt;

/// Where and why parsing stopped.
#[derive(Debug)]
pub struct Error {
    pub category: &'static str,
    pub path: String,
    pub message: String,
}

/// A parsed resource. `Display` shows it as a tree.
#[derive(Debug)]
pub struct Resource;

impl Resource {
    pub fn to_json(&self) -> String {
        String::new()
    }
}

impl fmt::Display for Resource {
    fn fmt(&self, _: &mut fmt::Formatter) -> fmt::Result {
        Ok(())
    }
}

pub fn parse(_json: &str) -> Result<Resource, Error> {
    Err(Error {
        category: "NOT_BUILT",
        path: String::new(),
        message: "the parser comes in stage 3".into(),
    })
}
