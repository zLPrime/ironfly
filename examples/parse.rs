//! Parses FHIR R4 JSON from a file, or from stdin without one, and prints the tree or the errors.
//!
//! ```sh
//! cargo run --example parse -- patient.json
//! ```
//!
//! Exits with 1 when the JSON has errors, and 2 when it can't be read.

use std::io::Read;
use std::process::ExitCode;

fn main() -> ExitCode {
    let text = match std::env::args().nth(1) {
        Some(path) => std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}")),
        None => {
            let mut text = String::new();
            let read = std::io::stdin().read_to_string(&mut text);
            read.map(|_| text).map_err(|e| format!("stdin: {e}"))
        }
    };
    let text = match text {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    match ironfly::parse(&text) {
        Ok(resource) => {
            print!("{resource}");
            ExitCode::SUCCESS
        }
        Err(errors) => {
            for error in errors {
                match error.path.as_str() {
                    "" => eprintln!("{}: {}", error.category, error.message),
                    path => eprintln!("{} {path}: {}", error.category, error.message),
                }
            }
            ExitCode::from(1)
        }
    }
}
