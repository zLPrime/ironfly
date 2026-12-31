//! Runs `cases.txt`: the rows that each view makes of a small resource. `sql_on_fhir.rs` runs SQL on FHIR's own tests.

#![allow(clippy::unwrap_used)]

use ironfly_table_maker::View;

/// `id; family = name.family; {"forEach":"name"}` as the selects of a view. A path alone also names its column.
fn view(text: &str) -> String {
    let (resource, selects) = text.split_once(' ').unwrap();
    let selects: Vec<_> = selects.split("; ").map(select).collect();
    let selects = selects.join(",");
    format!(r#"{{"resource":"{resource}","select":[{selects}]}}"#)
}

fn select(text: &str) -> String {
    if text.starts_with('{') {
        return text.into();
    }
    let (name, path) = text.split_once(" = ").unwrap_or((text, text));
    format!(r#"{{"column":[{{"name":"{name}","path":"{path}"}}]}}"#)
}

/// `Patient "active":true` as JSON.
fn resource(text: &str) -> String {
    if text.starts_with('{') {
        return text.into();
    }
    let (name, fields) = text.split_once(' ').unwrap_or((text, ""));
    let comma = if fields.is_empty() { "" } else { "," };
    format!(r#"{{"resourceType":"{name}"{comma}{fields}}}"#)
}

#[test]
fn every_case_gives_its_rows() {
    let (mut json, mut input, mut count) = (String::new(), String::new(), 0);
    let mut failures = String::new();
    for case in include_str!("cases.txt").split("\n\n") {
        let mut expected: Vec<(&str, &str)> = Vec::new();
        for line in case.lines().filter(|l| !l.starts_with('#')) {
            let (kind, value) = line.split_once(' ').unwrap_or((line, ""));
            match (kind, value.trim_start()) {
                ("view", value) => {
                    json = view(value);
                    input = resource("Patient");
                }
                // More of the view, or all of it.
                ("with", value) => json = format!("{{{value},{}", json.trim_start_matches('{')),
                ("json", value) => json = value.into(),
                ("in", value) => input = resource(value),
                (kind, value) => expected.push((kind, value)),
            }
        }
        let Some((kind, value)) = expected.first() else {
            continue;
        };
        count += 1;
        let result = View::new(&json).and_then(|view| {
            let rows = view.rows(&input)?;
            Ok(match *kind {
                "csv" => view.csv_header() + &rows.csv(),
                _ => rows.ndjson(),
            })
        });
        let lines: String = expected
            .iter()
            .map(|(_, line)| format!("{line}\n"))
            .collect();
        let is_right = match (*kind, &result) {
            ("row" | "csv", Ok(text)) => *text == lines,
            ("none", Ok(text)) => text.is_empty(),
            ("error", Err(error)) => error == value,
            _ => false,
        };
        if !is_right {
            failures += &format!("{json}\n{input}\n{case}\ngot {result:?}\n\n");
        }
    }
    assert!(failures.is_empty(), "\n{failures}");
    assert!(count > 60, "only {count} cases");
}
