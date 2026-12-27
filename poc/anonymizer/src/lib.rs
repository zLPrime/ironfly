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
//! Start with `anonymize.rs`. `poc/anonymizer/README.md` lists the rules it knows. One it doesn't is an error.

mod anonymize;
mod date;
mod hash;
mod methods;
mod path;
mod rules;
mod walk;

pub use rules::Rules;

/// Such as `INVALID_TYPE Patient.active: not a boolean`, one a line.
fn lines(errors: Vec<ironfly::Error>) -> String {
    let line = |e: &ironfly::Error| format!("{} {}: {}", e.category, e.path, e.message);
    errors.iter().map(line).collect::<Vec<_>>().join("\n")
}
