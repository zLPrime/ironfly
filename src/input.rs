//! New values from code, turned into elements with the checks of the parser.

use crate::{
    Category, Error, Resource,
    json::{self, Kind, MAX_DEPTH},
    meta::{self, Definition, Type},
    model::{Element, Value},
    parser::{check_extension, error, find, keep, not_found, parse_primitive},
    primitive,
};
use std::borrow::Cow;

/// A value for [`Resource::set`] or [`Resource::add`]: text, a `bool`, an `i32`, an [`Object`], a [`Resource`],
/// or a `Vec` or array of them.
///
/// Text works for every primitive, such as `"75.50"` for a decimal. There is no `f64`, as it would lose the last zero.
#[derive(Clone, Debug)]
pub struct Input(Data);

#[derive(Clone, Debug)]
enum Data {
    Text(String),
    Boolean(bool),
    Integer(i32),
    Object(Object),
    Resource(Resource),
    Array(Vec<Input>),
}

/// The elements of a new complex value, such as a HumanName. For a primitive, its `id` and extensions.
///
/// ```
/// use ironfly::{Object, Resource};
///
/// let mut patient = Resource::new("Patient").unwrap();
/// let name = Object::new().with("family", "Chalmers").with("given", ["Peter", "James"]);
/// patient.set("name", [name]).unwrap();
/// ```
#[derive(Clone, Debug, Default)]
pub struct Object(Vec<(String, Input)>);

impl Object {
    /// Without elements, which is an error if none is added, except in [`Resource::from_object`].
    pub fn new() -> Object {
        Object::default()
    }

    /// Adds an element, named as in JSON, such as `valueQuantity`. It is checked when the object is used.
    pub fn with(mut self, name: &str, value: impl Into<Input>) -> Object {
        self.0.push((name.into(), value.into()));
        self
    }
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

impl From<Object> for Input {
    fn from(object: Object) -> Input {
        Input(Data::Object(object))
    }
}

impl From<Resource> for Input {
    fn from(resource: Resource) -> Input {
        Input(Data::Resource(resource))
    }
}

impl<T: Into<Input>> From<Vec<T>> for Input {
    fn from(items: Vec<T>) -> Input {
        Input(Data::Array(items.into_iter().map(Into::into).collect()))
    }
}

impl<T: Into<Input>, const N: usize> From<[T; N]> for Input {
    fn from(items: [T; N]) -> Input {
        Vec::from(items).into()
    }
}

/// The definition of an element named as in JSON, but not `_birthDate`.
pub fn definition(t: &'static Type, name: &str, path: &str) -> Result<&'static Definition, Error> {
    match find(t, name) {
        Ok(d) if d.json_name == name => Ok(d),
        Ok(_) => Err(not_found(None, name, path)),
        Err(choice) => Err(not_found(choice, name, path)),
    }
}

/// All items of an element. `depth` counts the objects and arrays around it.
/// Like the parser's, the result is only used if there are no errors.
pub fn items(
    definition: &'static Definition,
    input: Input,
    path: &str,
    depth: usize,
    errors: &mut Vec<Error>,
) -> Vec<Element> {
    let (category, message) = match (input.0, definition.repeats) {
        (Data::Array(inputs), true) if !inputs.is_empty() => {
            let items = inputs.into_iter().enumerate();
            let items = items.filter_map(|(i, input)| {
                item(
                    definition,
                    input,
                    &format!("{path}[{i}]"),
                    depth + 1,
                    errors,
                )
            });
            return items.collect();
        }
        (Data::Array(_), true) => (Category::EmptyElement, "an empty array"),
        (_, true) => (Category::InvalidCardinality, "not an array"),
        (Data::Array(_), false) => (Category::InvalidCardinality, "an array"),
        (input, false) => {
            let item = item(definition, Input(input), path, depth, errors);
            return item.into_iter().collect();
        }
    };
    errors.push(error(category, path, message));
    Vec::new()
}

/// One item. A primitive gets a value or metadata, never both.
pub fn item(
    definition: &'static Definition,
    input: Input,
    path: &str,
    depth: usize,
    errors: &mut Vec<Error>,
) -> Option<Element> {
    let type_name = definition.type_name;
    let t = meta::find(type_name);
    let mut element = Element {
        definition,
        type_name: t.map_or(type_name, |t| t.shown_name),
        value: None,
        metadata: None,
    };
    let own_depth = match &input.0 {
        Data::Resource(resource) => resource.depth(),
        Data::Object(_) => 1,
        _ => 0,
    };
    if depth + own_depth > MAX_DEPTH {
        let message = format!("nesting over {MAX_DEPTH} levels");
        errors.push(error(Category::TooLarge, path, &message));
        return None;
    }
    match (input.0, t) {
        (Data::Resource(resource), Some(t)) if t.is_resource => {
            element.type_name = resource.type_name;
            element.value = Some(Value::Resource(resource));
        }
        (Data::Object(_), Some(t)) if t.is_resource => {
            errors.push(error(Category::MissingResourceType, path, "not a Resource"));
            return None;
        }
        (Data::Object(object), Some(t)) => {
            element.value = Some(Value::Complex(elements(t, object, path, depth + 1, errors)));
        }
        (Data::Object(object), None) if definition.metadata_name.is_some() => {
            let t = meta::find("Element")?; // Always there.
            element.metadata = Some(Value::Complex(elements(t, object, path, depth + 1, errors)));
        }
        (data, None) => element.value = Some(keep(from_code(type_name, data, path), errors)?),
        _ => {
            errors.push(error(
                Category::InvalidType,
                path,
                &format!("not a {type_name}"),
            ));
            return None;
        }
    }
    Some(element)
}

/// Those of a complex value, of a primitive's metadata, or of a resource, which may have none.
pub fn elements(
    t: &'static Type,
    object: Object,
    path: &str,
    depth: usize,
    errors: &mut Vec<Error>,
) -> Vec<Element> {
    if object.0.is_empty() && !t.is_resource {
        let message = "must have a value or children (ele-1)";
        errors.push(error(Category::EmptyElement, path, message));
        return Vec::new();
    }
    let mut elements = Vec::new();
    // Each element so far, even if it failed.
    let mut seen: Vec<&Definition> = Vec::new();
    for (name, input) in object.0 {
        let Some(definition) = keep(definition(t, &name, path), errors) else {
            continue;
        };
        let path = format!("{path}.{}", definition.name);
        if seen.iter().any(|d| d.json_name == name) {
            errors.push(error(
                Category::DuplicateKey,
                &path,
                &format!("duplicate {name}"),
            ));
        } else if seen.iter().any(|d| d.name == definition.name) {
            errors.push(error(
                Category::MultipleChoices,
                &path,
                &format!("also {name}"),
            ));
        } else {
            elements.extend(items(definition, input, &path, depth, errors));
        }
        seen.push(definition);
    }
    if t.shown_name == "Extension" {
        let names: Vec<_> = seen.iter().map(|d| d.name).collect();
        keep(
            check_extension(&names, url(&elements).as_deref(), path),
            errors,
        );
    }
    elements
}

/// Of an extension with these elements.
pub fn url(elements: &[Element]) -> Option<Cow<'_, str>> {
    elements.iter().find(|e| e.definition.name == "url")?.text()
}

/// A primitive value, checked as the JSON it would be.
fn from_code(type_name: &str, data: Data, path: &str) -> Result<Value, Error> {
    let is_string = primitive::fits(type_name, &Kind::String(String::new())) == Some(true);
    let text = match data {
        Data::Text(text) if is_string => serde_json::Value::from(text).to_string(),
        Data::Text(text) => text,
        Data::Boolean(value) => value.to_string(),
        Data::Integer(value) => value.to_string(),
        _ => {
            return Err(error(
                Category::InvalidType,
                path,
                &format!("not a {type_name}"),
            ));
        }
    };
    match json::read(&text) {
        // Not if it had spaces around it.
        Ok(json) if json.text == text => parse_primitive(type_name, &json, path),
        Err(e) if e.category == Category::TooLarge => Err(error(e.category, path, &e.message)),
        _ => {
            let message = format!("not a valid {type_name}");
            Err(error(Category::InvalidPrimitive, path, &message))
        }
    }
}
