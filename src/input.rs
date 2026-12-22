//! New values from code, turned into elements with the checks of the parser.

use crate::{
    Error,
    json::{self, Kind},
    meta::{self, Definition, Type},
    model::{Element, Value},
    parser::{error, find, keep, not_found, parse_primitive},
    primitive,
};

/// A value for [`Resource::set`]: text, a `bool` or an `i32`.
///
/// Text works for every primitive, such as `"75.50"` for a decimal. There is no `f64`, as it would lose the last zero.
#[derive(Clone, Debug)]
pub struct Input(Data);

#[derive(Clone, Debug)]
enum Data {
    Text(String),
    Boolean(bool),
    Integer(i32),
}

impl From<&str> for Input {
    fn from(text: &str) -> Input {
        Input(Data::Text(text.into()))
    }
}

impl From<String> for Input {
    fn from(text: String) -> Input {
        Input(Data::Text(text))
    }
}

impl From<bool> for Input {
    fn from(value: bool) -> Input {
        Input(Data::Boolean(value))
    }
}

impl From<i32> for Input {
    fn from(value: i32) -> Input {
        Input(Data::Integer(value))
    }
}

/// The definition of an element named as in JSON, but not `_birthDate`.
pub fn definition(t: &'static Type, name: &str, path: &str) -> Result<&'static Definition, Error> {
    if let Some(d) = t
        .elements
        .iter()
        .find(|d| d.name == name && name.ends_with("[x]"))
    {
        let message = format!("needs a type, such as {}", d.json_name);
        return Err(error("INVALID_CHOICE", &format!("{path}.{name}"), &message));
    }
    match find(t, name) {
        Ok(d) if d.json_name == name => Ok(d),
        Ok(_) => Err(not_found(None, name, path)),
        Err(choice) => Err(not_found(choice, name, path)),
    }
}

/// The new element. Like the parser's, it is only used if there are no errors.
pub fn items(
    definition: &'static Definition,
    input: Input,
    path: &str,
    errors: &mut Vec<Error>,
) -> Vec<Element> {
    if definition.repeats {
        errors.push(error("INVALID_CARDINALITY", path, "not an array"));
        return Vec::new();
    }
    let type_name = definition.type_name;
    let value = match meta::find(type_name) {
        Some(_) => Err(error("INVALID_TYPE", path, &format!("not a {type_name}"))),
        None => from_code(type_name, input.0, path),
    };
    let element = keep(value, errors).map(|value| Element {
        definition,
        type_name,
        value: Some(value),
        metadata: None,
    });
    element.into_iter().collect()
}

/// A primitive value, checked as the JSON it would be.
fn from_code(type_name: &str, data: Data, path: &str) -> Result<Value, Error> {
    let is_string = primitive::fits(type_name, &Kind::String(String::new())) == Some(true);
    let text = match data {
        Data::Text(text) if is_string => serde_json::Value::from(text).to_string(),
        Data::Text(text) => text,
        Data::Boolean(value) => value.to_string(),
        Data::Integer(value) => value.to_string(),
    };
    match json::read(&text) {
        // Not if it had spaces around it.
        Ok(json) if json.text == text => parse_primitive(type_name, &json, path),
        Err(e) if e.category == "TOO_LARGE" => Err(error(e.category, path, &e.message)),
        _ => {
            let message = format!("not a valid {type_name}");
            Err(error("INVALID_PRIMITIVE", path, &message))
        }
    }
}
