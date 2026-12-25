//! Turns JSON into the tree, guided by the metadata.
//!
//! Every error is collected. An element with an error isn't checked further, but the elements beside it,
//! and the other items of its array, are.

use crate::{
    Category, Error, Resource,
    json::{self, Json, Kind},
    meta::{self, Definition, Type},
    model::{Element, Value},
    primitive,
};
use std::slice;

/// Reads one R4 resource from JSON.
///
/// ```
/// let patient = ironfly::parse(r#"{"resourceType":"Patient","active":true}"#).unwrap();
/// assert_eq!(patient.resource_type(), "Patient");
///
/// let errors = ironfly::parse(r#"{"resourceType":"Patient","active":1,"age":40}"#).unwrap_err();
/// assert_eq!(errors.len(), 2);
/// ```
///
/// Returns the resource, or every error in the order of the JSON, never both.
/// Malformed JSON, a duplicate key, or a text over a limit, is always the only error.
pub fn parse(text: &str) -> Result<Resource, Vec<Error>> {
    let json = json::read(text).map_err(|e| vec![e])?;
    let mut errors = Vec::new();
    match parse_resource(&json, "", &mut errors) {
        Some(resource) if errors.is_empty() => Ok(resource),
        _ => Err(errors),
    }
}

/// `path` is empty at the root, where the resource's path is its type, such as `Patient`.
/// Without a valid resourceType, none of its elements can be checked.
fn parse_resource(json: &Json, path: &str, errors: &mut Vec<Error>) -> Option<Resource> {
    let (t, fields, path) = keep(resource_type(json, path), errors)?;
    Some(Resource {
        type_name: t.shown_name,
        elements: parse_fields(t, fields, path, errors),
    })
}

type Fields<'a> = [(String, Json<'a>)];

fn resource_type<'a, 'b>(
    json: &'b Json<'a>,
    path: &'b str,
) -> Result<(&'static Type, &'b Fields<'a>, &'b str), Error> {
    let Kind::Object(fields) = &json.kind else {
        return Err(error(Category::InvalidType, path, "not an object"));
    };
    let Some((_, json)) = fields.iter().find(|(key, _)| key == "resourceType") else {
        return Err(error(
            Category::MissingResourceType,
            path,
            "no resourceType",
        ));
    };
    let Kind::String(name) = &json.kind else {
        let path = format!("{path}.resourceType");
        return Err(error(
            Category::InvalidType,
            path.trim_start_matches('.'),
            "not a string",
        ));
    };
    let path = if path.is_empty() { name } else { path };
    Ok((find_resource(name, path)?, fields, path))
}

pub fn find_resource(type_name: &str, path: &str) -> Result<&'static Type, Error> {
    match meta::find(type_name) {
        Some(t) if t.is_resource && !t.is_abstract => Ok(t),
        _ => {
            let message = format!("{type_name} is not a resource, or is abstract");
            Err(error(Category::UnknownResource, path, &message))
        }
    }
}

/// Returns the elements that parsed. They are only used if nothing failed.
fn parse_fields(
    parent: &'static Type,
    fields: &Fields,
    path: &str,
    errors: &mut Vec<Error>,
) -> Vec<Element> {
    let mut elements = Vec::new();
    // Each element read so far, even if it failed.
    let mut seen: Vec<&Definition> = Vec::new();
    for (key, _) in fields {
        if parent.is_resource && key == "resourceType" {
            continue; // Read by `parse_resource`.
        }
        let definition = match find(parent, key) {
            Ok(definition) => definition,
            Err(choice) => {
                errors.push(not_found(choice, key, path));
                continue;
            }
        };
        if seen.iter().any(|d| d.json_name == definition.json_name) {
            continue; // `birthDate` was read along with `_birthDate`.
        }
        let name = definition.name;
        let path = format!("{path}.{name}");
        let is_another_choice = seen.iter().any(|d| d.name == name);
        seen.push(definition);
        if is_another_choice {
            errors.push(error(
                Category::MultipleChoices,
                &path,
                &format!("also {key}"),
            ));
            continue;
        }
        parse_element(definition, fields, &path, &mut elements, errors);
    }
    elements
}

/// Adds an item to `elements` for each item of the element's value and metadata.
fn parse_element(
    definition: &'static Definition,
    fields: &Fields,
    path: &str,
    elements: &mut Vec<Element>,
    errors: &mut Vec<Error>,
) {
    let get = |name: &String| {
        let field = fields.iter().find(|(key, _)| key == name);
        field.map(|(_, json)| json)
    };
    let values = keep(items(definition, get(&definition.json_name), path), errors);
    let metadata = definition.metadata_name.as_ref().and_then(get);
    let metadata = keep(items(definition, metadata, path), errors);
    let (Some(values), Some(metadata)) = (values, metadata) else {
        return;
    };
    if !values.is_empty() && !metadata.is_empty() && values.len() != metadata.len() {
        let message = format!("{} values, {} metadata", values.len(), metadata.len());
        errors.push(error(Category::MetadataMismatch, path, &message));
        return;
    }
    let type_name = definition.type_name;
    for i in 0..values.len().max(metadata.len()) {
        let (value, metadata) = (values.get(i), metadata.get(i));
        let path = match definition.repeats {
            true => format!("{path}[{i}]"),
            false => path.into(),
        };
        let item = parse_item(type_name, value, metadata, &path, errors);
        // A null in both arrays is one error, reported for the value.
        let is_null = |json: Option<&Json>| json.is_some_and(|j| matches!(j.kind, Kind::Null));
        let metadata = match is_null(value) && is_null(metadata) {
            true => None,
            false => parse_item("Element", metadata, value, &path, errors),
        };
        let (Some(item), Some(metadata)) = (item, metadata) else {
            continue;
        };
        elements.push(Element {
            definition,
            type_name: match &item {
                Some(Value::Resource(r)) => r.type_name,
                _ => meta::find(type_name).map_or(type_name, |t| t.shown_name),
            },
            value: item,
            metadata,
        });
    }
}

/// The definition `key` names. If there is none, the choice element it would be, if any,
/// such as `value[x]` for `valueAddress` on Observation, or for `value`, which lacks a type.
pub fn find(
    parent: &'static Type,
    key: &str,
) -> Result<&'static Definition, Option<&'static Definition>> {
    let has_key = |d: &&Definition| d.json_name == key || d.metadata_name.as_deref() == Some(key);
    if let Some(definition) = parent.elements.iter().find(has_key) {
        return Ok(definition);
    }
    let is_choice = |d: &&Definition| {
        let prefix = d.name.strip_suffix("[x]");
        let type_name = prefix.and_then(|p| key.strip_prefix(p));
        type_name.is_some_and(|t| matches!(t, "" | "[x]") || t.starts_with(char::is_uppercase))
    };
    Err(parent.elements.iter().find(is_choice))
}

pub fn not_found(choice: Option<&Definition>, key: &str, path: &str) -> Error {
    match choice {
        Some(d) => {
            let path = format!("{path}.{}", d.name);
            let message = match key == d.name || d.name.strip_suffix("[x]") == Some(key) {
                true => format!("needs a type, such as {}", d.json_name),
                false => format!("{key} is not allowed"),
            };
            error(Category::InvalidChoice, &path, &message)
        }
        None => {
            let path = format!("{path}.{key}");
            error(Category::UnknownElement, &path, "not in the metadata")
        }
    }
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
    let wrong_count = |message| Err(error(Category::InvalidCardinality, path, message));
    match (&json.kind, definition.repeats) {
        (Kind::Null, _) => Err(error(Category::InvalidType, path, "null")),
        (Kind::Array(items), true) if items.is_empty() => {
            Err(error(Category::EmptyElement, path, "an empty array"))
        }
        (Kind::Array(items), true) => Ok(items),
        (_, true) => wrong_count("not an array"),
        (Kind::Array(_), false) => wrong_count("an array"),
        (_, false) => Ok(slice::from_ref(json)),
    }
}

/// `other` is the item's value if `json` is its metadata, and the reverse.
/// `None` if it failed, `Some(None)` if there is nothing to parse.
fn parse_item(
    type_name: &str,
    json: Option<&Json>,
    other: Option<&Json>,
    path: &str,
    errors: &mut Vec<Error>,
) -> Option<Option<Value>> {
    let is_null = |json: &Json| matches!(json.kind, Kind::Null);
    match (json, other) {
        (None, _) => Some(None),
        (Some(json), Some(other)) if is_null(json) && !is_null(other) => Some(Some(Value::Null)),
        (Some(json), _) => parse_value(type_name, json, path, errors).map(Some),
    }
}

fn parse_value(type_name: &str, json: &Json, path: &str, errors: &mut Vec<Error>) -> Option<Value> {
    if matches!(json.kind, Kind::Null) {
        errors.push(error(Category::InvalidType, path, "null"));
        return None;
    }
    // Before ele-1, so that `{}` is a resource with no resourceType.
    if meta::find(type_name).is_some_and(|t| t.is_resource) {
        return parse_resource(json, path, errors).map(Value::Resource);
    }
    match (meta::find(type_name), &json.kind) {
        (Some(t), Kind::Object(fields)) if !fields.is_empty() => {
            let elements = parse_fields(t, fields, path, errors);
            if type_name == "Extension" {
                // By key, so that an element with an error doesn't also count as missing.
                let names = fields
                    .iter()
                    .filter_map(|(key, _)| find(t, key).map_or_else(|choice| choice, Some));
                let names: Vec<_> = names.map(|d| d.name).collect();
                let url = fields.iter().find_map(|(key, json)| match &json.kind {
                    Kind::String(url) if key == "url" && primitive::is_valid("uri", json) => {
                        Some(url.as_str())
                    }
                    _ => None,
                });
                keep(check_extension(&names, url, path), errors)?;
            }
            Some(Value::Complex(elements))
        }
        _ => keep(parse_primitive(type_name, json, path), errors),
    }
}

/// A primitive value. Anything else here, even `{}`, is an error.
pub fn parse_primitive(type_name: &str, json: &Json, path: &str) -> Result<Value, Error> {
    let wrong_type = || error(Category::InvalidType, path, &format!("not a {type_name}"));
    let fits = primitive::fits(type_name, &json.kind);
    // An object is the wrong type for a primitive, even if it is empty.
    if fits.is_none() && matches!(&json.kind, Kind::Object(fields) if fields.is_empty()) {
        let message = "must have a value or children (ele-1)";
        return Err(error(Category::EmptyElement, path, message));
    }
    let text = json.text.to_string();
    match fits {
        Some(true) if !primitive::is_valid(type_name, json) => {
            let message = format!("not a valid {type_name}");
            Err(error(Category::InvalidPrimitive, path, &message))
        }
        Some(true) => Ok(Value::Primitive(text)),
        // `None`: a complex type that isn't an object.
        Some(false) | None => Err(wrong_type()),
    }
}

/// `names` are its elements, such as `value[x]`. `url` is `None` if it already has an error.
pub fn check_extension(names: &[&str], url: Option<&str>, path: &str) -> Result<(), Error> {
    let has = |name| names.contains(&name);
    let invalid = |message| Err(error(Category::InvalidExtension, path, message));
    match (has("url"), has("value[x]"), has("extension")) {
        (false, _, _) => invalid("no url"),
        (_, true, true) => invalid("both a value and nested extensions"),
        (_, false, false) => invalid("no value or nested extensions"),
        _ => url.map_or(Ok(()), |url| check_url(url, path)),
    }
}

/// "The url SHALL be a URL, not a URN", and "an absolute URL", except for a part of a complex extension:
/// https://hl7.org/fhir/R4/extensibility.html#extension
fn check_url(url: &str, path: &str) -> Result<(), Error> {
    // Such as `Patient.extension[0].extension[1]`.
    let parent = path.rsplit('.').nth(1).unwrap_or_default();
    let is_part = parent.starts_with("extension[") || parent.starts_with("modifierExtension[");
    let invalid = |message| Err(error(Category::InvalidExtension, path, message));
    match primitive::scheme(url) {
        Some(scheme) if scheme.eq_ignore_ascii_case("urn") => invalid("the url is a URN"),
        None if !is_part => invalid("the url is not absolute"),
        _ => Ok(()),
    }
}

/// Keeps the error, so that parsing can go on.
pub fn keep<T>(result: Result<T, Error>, errors: &mut Vec<Error>) -> Option<T> {
    result.map_err(|e| errors.push(e)).ok()
}

pub fn error(category: Category, path: &str, message: &str) -> Error {
    Error {
        category,
        path: path.into(),
        message: message.into(),
    }
}
