//! Runs `cases.txt`: which rules of R4 a small resource breaks, and where.

#![allow(clippy::unwrap_used)]

use ironfly_validator::{Answers, validate};

/// `pat-1 contact[1]` of each rule that doesn't hold, or `ok`.
fn broken(resource: &str) -> String {
    let (name, fields) = resource.split_once(' ').unwrap();
    let json = format!(r#"{{"resourceType":"{name}",{fields}}}"#);
    let issues = validate(&json, &Answers::default());
    assert!(ironfly::parse(&json).is_ok(), "{issues:?}: {json}");
    let is_rule = |id: &str| id.contains('-') && id != "dom-6";
    let found = issues.iter().filter(|i| is_rule(&i.id)).map(|issue| {
        let path = issue.path.strip_prefix(name).unwrap();
        let path = path.strip_prefix('.').unwrap_or(".");
        format!("{} {path}", issue.id)
    });
    let found: Vec<_> = found.collect();
    match found.is_empty() {
        true => "ok".into(),
        false => found.join(", "),
    }
}

#[test]
fn every_case_breaks_its_rules() {
    let mut failures = String::new();
    let cases = include_str!("cases.txt").lines();
    for line in cases.filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (expected, resource) = line.split_once('|').unwrap();
        let (expected, found) = (expected.trim(), broken(resource.trim()));
        if found != expected {
            failures += &format!("expected {expected}\n     got {found}\n      in {resource}\n");
        }
    }
    assert!(failures.is_empty(), "\n{failures}");
}

/// Else a rule could be wrong, or be left out without a word.
#[test]
fn every_rule_has_a_case_or_is_reported_as_unchecked() {
    let cases = include_str!("cases.txt");
    let rules = include_str!("../rules.txt").lines();
    for line in rules.filter(|l| !l.starts_with('#')) {
        let mut words = line.split_whitespace();
        let (key, _, context) = (words.next(), words.next(), words.next().unwrap());
        let key = key.unwrap();
        let resource = context.split('.').next().unwrap();
        let has_case = cases.lines().any(|l| {
            let (expected, json) = l.split_once('|').unwrap_or_default();
            let broken = expected
                .split(", ")
                .any(|e| e.starts_with(&format!("{key} ")));
            // Several resources have an `inv-1`.
            broken && (key != "inv-1" || json.trim().starts_with(resource))
        });
        let json = format!(r#"{{"resourceType":"{resource}"}}"#);
        let issues = validate(&json, &Answers::default());
        let is_unchecked = issues
            .iter()
            .any(|i| i.id == "UNCHECKED_RULES" && i.text.split([' ', ',']).any(|word| word == key));
        // Data types, whose rules are reported wherever they are.
        let is_type = ["ElementDefinition", "Extension"].contains(&resource) || key == "dom-6";
        // R4's ChargeItemDefinition has no name.
        let is_type = is_type || key == "cid-0";
        assert!(has_case != is_unchecked || is_type, "{line}");
    }
}

#[test]
fn an_unchecked_rule_is_reported_once() {
    let json = r#"{"resourceType":"StructureDefinition","differential":{"element":[{"path":"A"},{"path":"A.b"}]}}"#;
    let issues = validate(json, &Answers::default());
    let unchecked: Vec<_> = issues
        .iter()
        .filter(|i| i.id == "UNCHECKED_RULES")
        .collect();
    let paths: Vec<_> = unchecked.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "StructureDefinition",
            "StructureDefinition.differential.element[0]"
        ]
    );
    assert!(unchecked.iter().all(|i| !i.is_error()));
}
