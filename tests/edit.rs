//! Creates and edits resources the way a server would, with the public API only.

#![allow(clippy::unwrap_used)]

use ironfly::{Error, Resource};

/// Such as `INVALID_TYPE Patient.active`.
fn errors<T>(result: Result<T, Vec<Error>>) -> Vec<String> {
    let errors = result.err().unwrap_or_default().into_iter();
    errors
        .map(|e| format!("{} {}", e.category, e.path))
        .collect()
}

#[test]
fn a_new_resource_has_only_a_type() {
    let patient = Resource::new("Patient").unwrap();
    assert_eq!(patient.to_json(), r#"{"resourceType":"Patient"}"#);
}

#[test]
fn a_new_resource_needs_a_type_of_r4() {
    for name in ["Patients", "HumanName", "DomainResource", ""] {
        let expected = format!("UNSUPPORTED_RESOURCE {name}");
        assert_eq!(errors(Resource::new(name)), [expected]);
    }
}
