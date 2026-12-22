//! Creates and changes resources, with the checks of the parser.

use crate::{Error, Resource, parser};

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
}
