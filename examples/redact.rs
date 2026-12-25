//! Removes every name from a patient, also that of a contact, and prints the rest.
//!
//! ```sh
//! cargo run --example redact
//! ```
//!
//! `walk` doesn't enter nested resources, such as those of a Bundle: do the same with each `element.resource()`.

const PATIENT: &str = r#"{
    "resourceType": "Patient",
    "name": [{ "family": "Chalmers" }, { "given": ["Jim"] }],
    "contact": [{ "name": { "text": "Ann" }, "gender": "female" }],
    "birthDate": "1974-12-25"
}"#;

fn main() -> Result<(), Vec<ironfly::Error>> {
    let mut patient = ironfly::parse(PATIENT)?;
    let elements = patient.walk().into_iter();
    let names: Vec<_> = elements
        .filter(|(_, element)| element.type_name() == "HumanName")
        .map(|(path, _)| path)
        .collect();
    // From the last, so that the other paths stay right.
    for path in names.iter().rev() {
        patient.remove(path)?;
    }
    println!("{}", patient.to_json());
    Ok(())
}
