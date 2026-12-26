//! Removes every name from a patient, also that of a contact, and prints the rest.
//!
//! ```sh
//! cargo run --example redact
//! ```
//!
//! A contact with nothing but a name would be an error, as it can't be empty: remove the whole contact then.

const PATIENT: &str = r#"{
    "resourceType": "Patient",
    "name": [{ "family": "Chalmers" }, { "given": ["Jim"] }],
    "contact": [{ "name": { "text": "Ann" }, "gender": "female" }],
    "birthDate": "1974-12-25"
}"#;

fn main() -> Result<(), Vec<ironfly::Error>> {
    let mut patient = ironfly::parse(PATIENT)?;
    patient.remove("name")?;
    for i in 0..patient.all("contact").count() {
        patient.remove(&format!("contact[{i}].name"))?;
    }
    println!("{}", patient.to_json());
    Ok(())
}
