//! Checks what R4 asks of a resource beyond what `parse` needs to read it.

use crate::{
    Category, Error, Resource,
    meta::{self, ValueSet},
    model::{Element, Value},
    parser::{error, find_resource},
};

impl Resource {
    /// Checks it, and the resources nested in it, against the official R4 definitions.
    ///
    /// ```
    /// let json = r#"{"resourceType":"Observation","status":"final"}"#;
    /// let errors = ironfly::parse(json).unwrap().validate().unwrap_err();
    /// assert_eq!(errors.len(), 1);
    /// assert_eq!(errors[0].category, ironfly::Category::MissingElement);
    /// assert_eq!(errors[0].path, "Observation.code");
    /// ```
    ///
    /// Returns every error: missing required elements, references to a type that isn't allowed,
    /// and codes outside a required value set.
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
            errors.push(error(
                Category::MissingElement,
                &path,
                "required, but missing",
            ));
        }
    }
    for items in elements.chunk_by(|a, b| a.definition.name == b.definition.name) {
        for (i, item) in items.iter().enumerate() {
            let definition = item.definition;
            let path = match definition.repeats {
                true => format!("{path}.{}[{i}]", definition.name),
                false => format!("{path}.{}", definition.name),
            };
            if let Err(why) = check_reference(item) {
                errors.push(error(Category::InvalidReference, &path, &why));
            }
            if !has_allowed_code(item) {
                let why = format!("not in the value set {}", definition.allowed);
                errors.push(error(Category::InvalidCode, &path, &why));
            }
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

/// "When the type is provided directly, it SHALL agree with the type determined by resolving the resource":
/// https://hl7.org/fhir/R4/references.html#Reference
fn check_reference(item: &Element) -> Result<(), String> {
    if item.type_name != "Reference" {
        return Ok(());
    }
    let text = |name| item.get(name).and_then(Element::text);
    let (reference, stated) = (text("reference"), text("type"));
    let implied = reference.as_deref().and_then(type_in);
    if let (Some(implied), Some(stated)) = (implied, &stated)
        && implied != stated
    {
        return Err(format!("the reference is to a {implied}, not a {stated}"));
    }
    let allowed = item.definition.allowed;
    match implied.or(stated.as_deref()) {
        Some(name) if !allowed.is_empty() && !allowed.split('|').any(|a| a == name) => {
            Err(format!("{name} is not allowed, only {allowed}"))
        }
        _ => Ok(()),
    }
}

/// `Patient` in `Patient/1`, `http://example.org/fhir/Patient/1/_history/2` or `Patient?identifier=1`:
/// https://hl7.org/fhir/R4/references.html#literal and https://hl7.org/fhir/R4/http.html#trules
fn type_in(reference: &str) -> Option<&str> {
    let (path, is_search) = match reference.split_once('?') {
        Some((path, _)) => (path, true),
        None => (reference, false),
    };
    let parts: Vec<_> = path.split('/').collect();
    let (base, name) = match parts.as_slice() {
        [base @ .., name] if is_search => (base, name),
        [base @ .., name, _, "_history", _] | [base @ .., name, _] => (base, name),
        _ => return None,
    };
    let is_server = matches!(base, [] | ["http:" | "https:", "", _, ..]);
    (is_server && find_resource(name, "").is_ok()).then_some(name)
}

/// Whether its code is in its value set, if it has one that R4 lists.
/// Of a CodeableConcept, "one of the Coding values SHALL be from the specified value set":
/// https://hl7.org/fhir/R4/terminologies.html#required
fn has_allowed_code(item: &Element) -> bool {
    let value_set = meta::value_set(item.definition.allowed);
    let Some(ValueSet { url: None, systems }) = value_set else {
        return true;
    };
    let has = |words: &[&str], code: &str| words.iter().skip(1).any(|c| *c == code);
    match item.type_name {
        // With only an extension, there is no code to check.
        "code" => item
            .text()
            .is_none_or(|code| systems.iter().any(|s| has(s, &code))),
        _ => item.all("coding").any(|coding| {
            let text = |name| coding.get(name).and_then(Element::text);
            let (Some(system), Some(code)) = (text("system"), text("code")) else {
                return false;
            };
            systems
                .iter()
                .any(|s| s.first() == Some(&&*system) && has(s, &code))
        }),
    }
}
