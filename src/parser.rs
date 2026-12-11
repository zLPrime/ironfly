//! Turns JSON into the tree, guided by the metadata.

use crate::{
    Error, Resource,
    json::{self, Json, Kind},
    meta::{self, Definition, Type},
    model::{Element, Value},
    primitive,
};
use std::slice;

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
    match meta::find(&name) {
        Some(t) if t.is_resource => Ok(Resource {
            type_name: t.shown_name,
            elements: parse_fields(t, &fields, &name)?,
        }),
        _ => Err(error("UNSUPPORTED_RESOURCE", &name, "not in the metadata")),
    }
}

fn parse_fields(
    parent: &'static Type,
    fields: &[(String, Json)],
    path: &str,
) -> Result<Vec<Element>, Error> {
    let mut elements = Vec::new();
    for (name, json) in fields {
        let path = format!("{path}.{name}");
        let Some(definition) = parent.elements.iter().find(|d| d.name == name) else {
            return Err(error("UNKNOWN_ELEMENT", &path, "not in the metadata"));
        };
        let type_name = definition.type_name;
        for item in items(definition, json, &path)? {
            elements.push(Element {
                definition,
                type_name: meta::find(type_name).map_or(type_name, |t| t.shown_name),
                value: parse_value(type_name, item, &path)?,
            });
        }
    }
    Ok(elements)
}

/// The array's items, or just `json` if the element doesn't repeat.
fn items<'a, 'b>(
    definition: &Definition,
    json: &'b Json<'a>,
    path: &str,
) -> Result<&'b [Json<'a>], Error> {
    let wrong_count = |message| Err(error("INVALID_CARDINALITY", path, message));
    match (&json.kind, definition.repeats) {
        (Kind::Null, _) => Err(error("INVALID_TYPE", path, "null")),
        (Kind::Array(items), true) if items.is_empty() => wrong_count("an empty array"),
        (Kind::Array(items), true) => Ok(items),
        (_, true) => wrong_count("not an array"),
        (Kind::Array(_), false) => wrong_count("an array"),
        (_, false) => Ok(slice::from_ref(json)),
    }
}

fn parse_value(type_name: &str, json: &Json, path: &str) -> Result<Value, Error> {
    let wrong_type = || error("INVALID_TYPE", path, &format!("not a {type_name}"));
    if let Some(t) = meta::find(type_name) {
        return match &json.kind {
            Kind::Object(fields) => Ok(Value::Complex(parse_fields(t, fields, path)?)),
            _ => Err(wrong_type()),
        };
    }
    let text = json.text.to_string();
    match primitive::fits(type_name, &json.kind) {
        Some(true) if !primitive::is_valid(type_name, json) => {
            let message = format!("not a valid {type_name}");
            Err(error("INVALID_PRIMITIVE", path, &message))
        }
        Some(true) => Ok(Value::Primitive(text)),
        Some(false) => Err(wrong_type()),
        None if matches!(json.kind, Kind::Null) => Err(wrong_type()),
        None => Ok(Value::Raw(text)),
    }
}

fn error(category: &'static str, path: &str, message: &str) -> Error {
    Error {
        category,
        path: path.into(),
        message: message.into(),
    }
}
