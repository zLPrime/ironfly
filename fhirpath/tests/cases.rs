//! Runs `cases.txt`: what each path finds in a small resource.

#![allow(clippy::panic, clippy::unwrap_used)]

use ironfly_fhirpath::{Context, Item, Path};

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
    let (mut resource, mut context) = (None, Context::new());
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
        if let Some((kind, texts)) = line
            .strip_prefix("constants ")
            .and_then(|l| l.split_once(' '))
        {
            let kind = match kind {
                "Decimal" => Item::Decimal,
                "Date" => Item::Date,
                "DateTime" => Item::DateTime,
                "Time" => Item::Time,
                _ => panic!("{line}"),
            };
            for text in texts.split(' ') {
                context.constant(text, kind(text.into()));
            }
            continue;
        }
        let (path, expected) = line.rsplit_once("=> ").unwrap();
        // Spaces inside are part of the case, but not those before the arrow.
        let path = path.trim_end();
        let found = Path::new_with(path, &context)
            .and_then(|p| p.evaluate_with(resource.as_ref().unwrap(), &context));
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
