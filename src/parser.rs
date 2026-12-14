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
    parse_resource(&json, "")
}

/// `path` is empty at the root, where the resource's path is its type, such as `Patient`.
fn parse_resource(json: &Json, path: &str) -> Result<Resource, Error> {
    let Kind::Object(fields) = &json.kind else {
        return Err(error("MISSING_RESOURCE_TYPE", path, "not an object"));
    };
    let Some((_, json)) = fields.iter().find(|(key, _)| key == "resourceType") else {
        return Err(error("MISSING_RESOURCE_TYPE", path, "no resourceType"));
    };
    let Kind::String(name) = &json.kind else {
        let path = format!("{path}.resourceType");
        return Err(error(
            "INVALID_TYPE",
            path.trim_start_matches('.'),
            "not a string",
        ));
    };
    let path = if path.is_empty() { name } else { path };
    match meta::find(name) {
        Some(t) if t.is_resource && !t.is_abstract => Ok(Resource {
            type_name: t.shown_name,
            elements: parse_fields(t, fields, path)?,
        }),
        _ => {
            let message = format!("{name} is not a resource, or is abstract");
            Err(error("UNSUPPORTED_RESOURCE", path, &message))
        }
    }
}

fn parse_fields(
    parent: &'static Type,
    fields: &[(String, Json)],
    path: &str,
) -> Result<Vec<Element>, Error> {
    let mut elements: Vec<Element> = Vec::new();
    for (key, _) in fields {
        if parent.is_resource && key == "resourceType" {
            continue; // Read by `parse_resource`.
        }
        let definition = find(parent, key, path)?;
        let name = definition.name;
        let path = format!("{path}.{name}");
        if let Some(earlier) = elements.iter().find(|e| e.definition.name == name) {
            if earlier.definition.json_name == definition.json_name {
                continue; // `birthDate` was read along with `_birthDate`.
            }
            return Err(error("MULTIPLE_CHOICES", &path, &format!("also {key}")));
        }
        let get = |name: &String| {
            let field = fields.iter().find(|(key, _)| key == name);
            field.map(|(_, json)| json)
        };
        let values = items(definition, get(&definition.json_name), &path)?;
        let metadata = definition.metadata_name.as_ref().and_then(get);
        let metadata = items(definition, metadata, &path)?;
        if !values.is_empty() && !metadata.is_empty() && values.len() != metadata.len() {
            let message = format!("{} values, {} metadata", values.len(), metadata.len());
            return Err(error("INVALID_CARDINALITY", &path, &message));
        }
        let type_name = definition.type_name;
        for i in 0..values.len().max(metadata.len()) {
            let (value, metadata) = (values.get(i), metadata.get(i));
            let path = match definition.repeats {
                true => format!("{path}[{i}]"),
                false => path.clone(),
            };
            let item = parse_item(type_name, value, metadata, &path)?;
            elements.push(Element {
                definition,
                type_name: match &item {
                    Some(Value::Resource(r)) => r.type_name,
                    _ => meta::find(type_name).map_or(type_name, |t| t.shown_name),
                },
                value: item,
                metadata: parse_item("Element", metadata, value, &path)?,
            });
        }
    }
    Ok(elements)
}

fn find(parent: &'static Type, key: &str, path: &str) -> Result<&'static Definition, Error> {
    let has_key = |d: &&Definition| d.json_name == key || d.metadata_name.as_deref() == Some(key);
    if let Some(definition) = parent.elements.iter().find(has_key) {
        return Ok(definition);
    }
    let is_choice = |d: &&Definition| {
        let prefix = d.name.strip_suffix("[x]");
        let type_name = prefix.and_then(|p| key.strip_prefix(p));
        type_name.is_some_and(|t| t.starts_with(char::is_uppercase))
    };
    Err(match parent.elements.iter().find(is_choice) {
        Some(d) => {
            let path = format!("{path}.{}", d.name);
            error("INVALID_CHOICE", &path, &format!("{key} is not allowed"))
        }
        None => {
            let path = format!("{path}.{key}");
            error("UNKNOWN_ELEMENT", &path, "not in the metadata")
        }
    })
}

/// The array's items, or just `json` if the element doesn't repeat.
fn items<'a, 'b>(
    definition: &Definition,
    json: Option<&'b Json<'a>>,
    path: &str,
) -> Result<&'b [Json<'a>], Error> {
    let Some(json) = json else {
        return Ok(&[]);
    };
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

/// `other` is the item's value if `json` is its metadata, and the reverse.
fn parse_item(
    type_name: &str,
    json: Option<&Json>,
    other: Option<&Json>,
    path: &str,
) -> Result<Option<Value>, Error> {
    let is_null = |json: &Json| matches!(json.kind, Kind::Null);
    match (json, other) {
        (None, _) => Ok(None),
        (Some(json), Some(other)) if is_null(json) && !is_null(other) => Ok(Some(Value::Null)),
        (Some(json), _) => parse_value(type_name, json, path).map(Some),
    }
}

fn parse_value(type_name: &str, json: &Json, path: &str) -> Result<Value, Error> {
    // Before ele-1, so that `{}` is a resource with no resourceType.
    if meta::find(type_name).is_some_and(|t| t.is_resource) {
        return parse_resource(json, path).map(Value::Resource);
    }
    let wrong_type = || error("INVALID_TYPE", path, &format!("not a {type_name}"));
    let fits = primitive::fits(type_name, &json.kind);
    // An object is the wrong type for a primitive, even if it is empty.
    if fits.is_none() && matches!(&json.kind, Kind::Object(fields) if fields.is_empty()) {
        let message = "must have a value or children (ele-1)";
        return Err(error("EMPTY_ELEMENT", path, message));
    }
    if let Some(t) = meta::find(type_name) {
        return match &json.kind {
            Kind::Object(fields) => {
                let elements = parse_fields(t, fields, path)?;
                if type_name == "Extension" {
                    check_extension(&elements, path)?;
                }
                Ok(Value::Complex(elements))
            }
            _ => Err(wrong_type()),
        };
    }
    let text = json.text.to_string();
    match fits {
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

fn check_extension(elements: &[Element], path: &str) -> Result<(), Error> {
    let has = |name| elements.iter().any(|e| e.definition.name == name);
    let invalid = |message| Err(error("INVALID_EXTENSION", path, message));
    match (has("url"), has("value[x]"), has("extension")) {
        (false, _, _) => invalid("no url"),
        (_, true, true) => invalid("both a value and nested extensions"),
        (_, false, false) => invalid("no value or nested extensions"),
        _ => Ok(()),
    }
}

fn error(category: &'static str, path: &str, message: &str) -> Error {
    Error {
        category,
        path: path.into(),
        message: message.into(),
    }
}
