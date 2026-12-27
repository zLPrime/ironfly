//! Runs `cases.txt`: what each path finds in a small resource.

#![allow(clippy::panic, clippy::unwrap_used)]

use ironfly_fhirpath::{Item, Path};

/// As `cases.txt` writes an item.
fn show(item: &Item) -> String {
    match item {
        Item::Resource(resource) => resource.resource_type().into(),
        // Only a primitive has text, or no elements but its metadata.
        Item::Element(e)
            if e.text().is_some() || !e.type_name().starts_with(char::is_uppercase) =>
        {
            format!("{}:{}", e.type_name(), e.text().unwrap_or_default())
        }
        Item::Element(e) => e.type_name().into(),
        Item::String(text) => format!("'{text}'"),
        other => other.text().unwrap().into(),
    }
}

#[test]
fn every_case_gives_its_result() {
    let mut resource = None;
    let mut count = 0;
    let mut failures = String::new();
    let lines = include_str!("cases.txt").lines();
    for line in lines.filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if let Some((name, fields)) = line.strip_prefix("in ").and_then(|l| l.split_once(' ')) {
            let json = format!(r#"{{"resourceType":"{name}",{fields}}}"#);
            let parsed = ironfly::parse(&json);
            resource = Some(parsed.unwrap_or_else(|e| panic!("{line}\n{e:?}")));
            continue;
        }
        let (path, expected) = line.rsplit_once("=> ").unwrap();
        // Spaces inside are part of the case, but not those before the arrow.
        let path = path.trim_end();
        let found = Path::new(path).and_then(|p| p.evaluate(resource.as_ref().unwrap()));
        let passes = match (&found, expected.strip_prefix("ERROR ")) {
            (Err(error), Some(expected)) => {
                let (at, message) = expected.split_once(' ').unwrap();
                error.at.to_string() == at && error.message.contains(message)
            }
            (Ok(items), None) if items.is_empty() => expected == "nothing",
            (Ok(items), None) => {
                let items: Vec<_> = items.iter().map(show).collect();
                items.join(" | ") == expected
            }
            _ => false,
        };
        count += 1;
        if !passes {
            let found = match found {
                Ok(items) => items.iter().map(show).collect::<Vec<_>>().join(" | "),
                Err(error) => format!("ERROR {} {}", error.at, error.message),
            };
            failures += &format!("{path}\n  expected {expected}\n  found    {found}\n");
        }
    }
    let failed = failures.lines().count() / 3;
    println!("{} passed, {failed} failed", count - failed);
    assert!(
        failures.is_empty(),
        "{failed} of {count} failed:\n{failures}"
    );
}
