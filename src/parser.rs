//! Turns JSON into the tree.

use crate::{
    Error, Resource,
    json::{self, Kind},
};

pub fn parse(text: &str) -> Result<Resource, Error> {
    let json = json::read(text).map_err(|why| error("MALFORMED_JSON", "", &why))?;
    let Kind::Object(mut fields) = json.kind else {
        return Err(error("MISSING_RESOURCE_TYPE", "", "not an object"));
    };
    let Some(index) = fields.iter().position(|(key, _)| key == "resourceType") else {
        return Err(error("MISSING_RESOURCE_TYPE", "", "no resourceType"));
    };
    let Kind::String(name) = fields.remove(index).1.kind else {
        return Err(error("INVALID_TYPE", "resourceType", "not a string"));
    };
    Err(error("UNSUPPORTED_RESOURCE", &name, "not built"))
}

fn error(category: &'static str, path: &str, message: &str) -> Error {
    Error {
        category,
        path: path.into(),
        message: message.into(),
    }
}
