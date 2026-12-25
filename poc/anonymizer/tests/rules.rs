//! Runs `cases.txt`: what each rule does to a small resource. `compare.cs` runs Microsoft's own tests.

#![allow(clippy::unwrap_used)]

use ironfly_anonymizer::Rules;
use same_json::same_json;

#[path = "../../../tests/same_json/mod.rs"]
mod same_json;

/// 2026-12-25.
const TODAY: i64 = 20812;

const SYSTEM: &str = r#""system":"http://terminology.hl7.org/CodeSystem/v3-ObservationValue","#;
/// The system, code and display of each label.
const LABELS: [(&str, &str, &str); 6] = [
    (SYSTEM, "REDACTED", "redacted"),
    (SYSTEM, "ABSTRED", "abstracted"),
    (SYSTEM, "CRYTOHASH", "cryptographic hash function"),
    (
        "",
        "PERTURBED",
        "exact value is replaced with another exact value",
    ),
    (
        "",
        "SUBSTITUTED",
        "exact value is replaced with a predefined value",
    ),
    (
        "",
        "GENERALIZED",
        "exact value is replaced with a general value",
    ),
];

/// `Patient.name redact`, `Patient.name substitute {"text":"x"}` or `Patient.telecom.rank generalize {"$this>1":"2"}`.
fn rule(text: &str) -> String {
    let (path, method) = text.split_once(' ').unwrap();
    let (method, setting) = method.split_once(' ').unwrap_or((method, ""));
    let setting = match method {
        "substitute" => format!(r#","replaceWith":{setting}"#),
        "generalize" => format!(r#","cases":{setting}"#),
        _ => String::new(),
    };
    format!(r#"{{"path":"{path}","method":"{method}"{setting}}}"#)
}

/// `Patient "active":true` as JSON, with the coding for a `@REDACTED`.
fn resource(text: &str) -> String {
    let (name, fields) = text.split_once(' ').unwrap_or((text, ""));
    let comma = if fields.is_empty() { "" } else { "," };
    let json = format!(r#"{{"resourceType":"{name}"{comma}{fields}}}"#);
    LABELS.iter().fold(json, |json, (system, code, display)| {
        let coding = format!(r#"{{{system}"code":"{code}","display":"{display}"}}"#);
        json.replace(&format!("@{code}"), &coding)
    })
}

#[test]
fn every_case_gives_its_result() {
    let text = include_str!("cases.txt");
    let (mut rules, mut input, mut count) = (String::new(), String::new(), 0);
    let mut failures = String::new();
    for line in text
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let (kind, value) = line.split_once(' ').unwrap();
        let value = value.trim();
        match kind {
            "rules" => {
                let list: Vec<_> = value.split("; ").map(rule).collect();
                let keys = r#""dateShiftKey":"123","cryptoHashKey":"123""#;
                rules = format!(
                    r#"{{"fhirPathRules":[{}],"parameters":{{{keys}}}}}"#,
                    list.join(",")
                );
                input = resource("Patient");
            }
            // More of the parameters, or all of the rules as JSON.
            "with" => {
                rules = rules.replace(r#""parameters":{"#, &format!(r#""parameters":{{{value},"#))
            }
            "json" => rules = value.into(),
            "in" => input = resource(value),
            _ => {
                count += 1;
                let result = Rules::new(&rules).and_then(|rules| rules.anonymize(&input, TODAY));
                let is_right = match (kind, &result) {
                    ("same", Ok(json)) => same_json(json, &input),
                    ("out", Ok(json)) => same_json(json, &resource(value)),
                    ("error", Err(error)) => error.contains(value),
                    _ => false,
                };
                if !is_right {
                    failures += &format!("{rules}\n{input}\n{line}\ngot {result:?}\n\n");
                }
            }
        }
    }
    assert!(failures.is_empty(), "\n{failures}");
    assert!(count > 100, "only {count} cases");
}

/// Microsoft's own files start with one.
#[test]
fn rules_may_start_with_a_byte_order_mark() {
    let rules = "\u{feff}{\"fhirPathRules\":[{\"path\":\"Patient\",\"method\":\"redact\"}]}";
    assert!(Rules::new(rules).is_ok());
}
