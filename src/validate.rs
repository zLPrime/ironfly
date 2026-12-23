//! Checks what R4 asks of a resource beyond what `parse` needs to read it.

use crate::{
    Error, Resource, meta,
    model::{Element, Value},
    parser::error,
};

impl Resource {
    /// Checks it, and the resources nested in it, against the official R4 definitions.
    ///
    /// ```
    /// let json = r#"{"resourceType":"Observation","status":"final"}"#;
    /// let errors = ironfly::parse(json).unwrap().validate().unwrap_err();
    /// assert_eq!(errors.len(), 1);
    /// assert_eq!(errors[0].category, "MISSING_ELEMENT");
    /// assert_eq!(errors[0].path, "Observation.code");
    /// ```
    ///
    /// Returns every error. So far these are only missing required elements.
    pub fn validate(&self) -> Result<(), Vec<Error>> {
        let mut errors = Vec::new();
        check(self.type_name, &self.elements, self.type_name, &mut errors);
        match errors.is_empty() {
            true => Ok(()),
            false => Err(errors),
        }
    }
}

/// `type_name` as in the metadata, such as `Patient.contact`.
fn check(type_name: &str, elements: &[Element], path: &str, errors: &mut Vec<Error>) {
    let definitions = meta::find(type_name).map_or(&[][..], |t| &t.elements);
    let required = definitions.iter().filter(|d| d.is_required);
    let mut required: Vec<_> = required.map(|d| d.name).collect();
    required.dedup(); // A choice has a definition for each of its types.
    for name in required {
        if !elements.iter().any(|e| e.definition.name == name) {
            let path = format!("{path}.{name}");
            errors.push(error("MISSING_ELEMENT", &path, "required, but missing"));
        }
    }
    for items in elements.chunk_by(|a, b| a.definition.name == b.definition.name) {
        for (i, item) in items.iter().enumerate() {
            let definition = item.definition;
            let path = match definition.repeats {
                true => format!("{path}.{}[{i}]", definition.name),
                false => format!("{path}.{}", definition.name),
            };
            let halves = [
                (definition.type_name, &item.value),
                ("Element", &item.metadata),
            ];
            for (type_name, half) in halves {
                match half {
                    Some(Value::Complex(inside)) => check(type_name, inside, &path, errors),
                    Some(Value::Resource(r)) => check(r.type_name, &r.elements, &path, errors),
                    Some(Value::Primitive(_) | Value::Null) | None => {}
                }
            }
        }
    }
}
