//! Any text parses or gives errors, without a panic. One that parses is written as the same JSON, and can be read.

#![no_main]

use ironfly::{Answer, Element, parse};
use libfuzzer_sys::fuzz_target;
use same_json::same_json;

#[path = "../../tests/same_json/mod.rs"]
mod same_json;
#[path = "../save_input.rs"]
mod save_input;

fuzz_target!(init: save_input::save_input_on_panic(), |json: &str| {
    let Ok(resource) = parse(json) else {
        return;
    };
    let written = resource.to_json();
    assert!(same_json(json, &written), "changed to {written}");
    let again = parse(&written).expect("the written JSON parses");
    assert_eq!(again.to_string(), resource.to_string());
    resource.children().for_each(read);
    let _ = resource.validate();
    let _ = resource.validate_with(|_| Answer::Unknown);
});

/// Every way to read a value, none of which may panic.
fn read(element: &Element) {
    let _ = (element.text(), element.as_bool(), element.as_i32());
    let _ = (element.as_f64(), element.as_date_time(), element.as_time());
    let _ = (element.get("value[x]"), element.extension("a"));
    element.children().for_each(read);
    if let Some(resource) = element.resource() {
        resource.children().for_each(read);
    }
}
