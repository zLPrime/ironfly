//! Any text is a FHIRPath or gives an error, without a panic. A decimal it computes is one of JSON.

#![no_main]

use ironfly_fhirpath::{Context, Item, Path};
use libfuzzer_sys::fuzz_target;
use serde_json::value::RawValue;

#[path = "../save_input.rs"]
mod save_input;

const OBSERVATION: &str = r#"{"resourceType":"Observation","status":"final","effectiveDateTime":"2012-02-29T23:00:00-05:00",
    "issued":"2012-03-01T04:00:00.000Z","valueQuantity":{"value":75.50},"component":[{"valueInteger":-4},{"valueTime":"10:30:31"},
    {"valueRange":{"low":{"value":1e100},"high":{"value":1E-2}}},{"valuePeriod":{"start":"2012","end":"2012-03"}}]}"#;

// A line of `fhirpath/tests/cases.txt` works too.
fuzz_target!(init: save_input::save_input_on_panic(), |line: &str| {
    let path = line.split("=>").next().unwrap_or_default();
    let mut context = Context::new();
    // The constant of %`2012-03` is its name, as in the cases.
    for name in path.split('`').skip(1).step_by(2) {
        let kind = match (name.contains(':'), name.contains('T'), name.get(4..5)) {
            (true, true, _) => Item::DateTime,
            (true, false, _) => Item::Time,
            (_, _, None | Some("-")) if name.len() > 3 => Item::Date,
            _ => Item::Decimal,
        };
        context.constant(name, kind(name.into()));
    }
    let Ok(path) = Path::new_with(path, &context) else {
        return;
    };
    let resource = ironfly::parse(OBSERVATION).expect("valid");
    for item in path.evaluate_with(&resource, &context).unwrap_or_default() {
        let text = item.text().unwrap_or_default();
        if let Item::Decimal(_) = item {
            assert!(serde_json::from_str::<&RawValue>(&text).is_ok(), "{text}");
        }
    }
});
