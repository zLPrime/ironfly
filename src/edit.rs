//! Creates and changes resources, with the checks of the parser.

use crate::{
    Error, Input, Resource,
    input::{definition, items},
    model::Element,
    parser,
};

impl Resource {
    /// A resource without elements.
    ///
    /// ```
    /// let patient = ironfly::Resource::new("Patient").unwrap();
    /// assert_eq!(patient.to_json(), r#"{"resourceType":"Patient"}"#);
    /// ```
    pub fn new(type_name: &str) -> Result<Resource, Vec<Error>> {
        let t = parser::find_resource(type_name, type_name).map_err(|e| vec![e])?;
        Ok(Resource {
            type_name: t.shown_name,
            elements: Vec::new(),
        })
    }

    /// Creates an element, or replaces it. If there is an error, nothing changes.
    ///
    /// ```
    /// let mut patient = ironfly::Resource::new("Patient").unwrap();
    /// patient.set("birthDate", "1974-12-25").unwrap();
    ///
    /// let errors = patient.set("birthDate", "yesterday").unwrap_err();
    /// assert_eq!(errors[0].path, "Patient.birthDate");
    /// assert_eq!(patient.get("birthDate").unwrap().text().unwrap(), "1974-12-25");
    /// ```
    ///
    /// Of a primitive, text sets the value and keeps the `id` and extensions. An [`Object`](crate::Object) does the reverse.
    pub fn set(&mut self, name: &str, value: impl Into<Input>) -> Result<(), Vec<Error>> {
        let t = parser::find_resource(self.type_name, self.type_name).map_err(|e| vec![e])?;
        let definition = definition(t, name, self.type_name).map_err(|e| vec![e])?;
        let path = format!("{}.{}", self.type_name, definition.name);
        let mut errors = Vec::new();
        let mut new = items(definition, value.into(), &path, 1, &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }
        let is_old = |e: &Element| e.definition.name == definition.name;
        let start = self.elements.iter().position(is_old);
        let start = start.unwrap_or(self.elements.len());
        let count = self.elements.iter().filter(|e| is_old(e)).count();
        if let (Some(old), [new], false) =
            (self.elements.get(start), &mut new[..], definition.repeats)
        {
            keep_other_half(old, new);
        }
        self.elements.splice(start..start + count, new);
        Ok(())
    }
}

/// A primitive's metadata if only its value is new, or the reverse. Not for a choice of another type.
fn keep_other_half(old: &Element, new: &mut Element) {
    if old.definition.json_name == new.definition.json_name {
        new.value = new.value.take().or_else(|| old.value.clone());
        new.metadata = new.metadata.take().or_else(|| old.metadata.clone());
    }
}
