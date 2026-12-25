//! Removes personal data from FHIR R4 resources, by the rules of Microsoft's tool.
//!
//! ```
//! use ironfly_anonymizer::Rules;
//!
//! let rules = Rules::new(r#"{"fhirPathRules":[{"path":"Patient.name","method":"redact"}]}"#).unwrap();
//! let patient = r#"{"resourceType":"Patient","active":true,"name":[{"family":"Chalmers"}]}"#;
//! let days_since_1970 = 20812;
//! let anonymous = rules.anonymize(patient, days_since_1970).unwrap();
//! assert!(!anonymous.contains("Chalmers"));
//! ```
//!
//! It only takes and gives text: files, processes and the clock are for the programs that use it.
//! `docs/spec.md` lists the rules it knows. One it doesn't is an error.

mod anonymize;
mod date;
mod generalize;
mod hash;
#[path = "../../../src/json.rs"]
mod json; // Ironfly's own: it reports a duplicate key, of which `serde_json` would drop one.
mod node;
mod path;
mod rules;
mod substitute;

pub use rules::Rules;

use ironfly::{Category, Error};

/// Such as `INVALID_TYPE Patient.active: not a boolean`.
fn lines(errors: Vec<Error>) -> Vec<String> {
    let line = |e: Error| match e.path.as_str() {
        "" => format!("{}: {}", e.category, e.message),
        path => format!("{} {path}: {}", e.category, e.message),
    };
    errors.into_iter().map(line).collect()
}
