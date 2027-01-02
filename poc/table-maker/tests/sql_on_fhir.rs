//! Runs SQL on FHIR's tests, which `dotnet run tests/sql-on-fhir.cs` downloads. See `poc/table-maker/README.md`.

#![allow(clippy::indexing_slicing, clippy::unwrap_used)]

use ironfly_table_maker::View;
use serde_json::{Value, from_str};
use std::{fs, path::Path};

#[test]
#[ignore = "needs the downloaded tests"]
fn every_view_gives_its_rows() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/sql-on-fhir/tests");
    let files = fs::read_dir(folder).unwrap().map(|f| f.unwrap().path());
    let mut files: Vec<_> = files.collect();
    files.sort();
    let (mut passed, mut failed) = (0, 0);
    for path in files {
        let file: Value = from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        for test in list(&file["tests"]) {
            let name = path.file_stem().unwrap().to_str().unwrap();
            let title = test["title"].as_str().unwrap();
            let found = run(test, list(&file["resources"]));
            let passes = match &found {
                // Not every error is a right one, so they are for people to read.
                Err(why) => {
                    println!("error {name}: {title}: {why}");
                    test["expectError"] == true
                }
                Ok(rows) => {
                    test["expect"].is_array() && sorted(rows) == sorted(list(&test["expect"]))
                }
            };
            match passes {
                true => passed += 1,
                false => {
                    failed += 1;
                    println!(
                        "FAIL  {name}: {title}\n  expected {}\n  found    {found:?}",
                        test["expect"]
                    );
                }
            }
        }
    }
    println!("{passed} passed, {failed} failed");
    assert_eq!(failed, 0);
    // Otherwise a test that isn't read would go unnoticed.
    assert_eq!(passed, 144);
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The order of the rows isn't part of the result, and that of their columns has `expectColumns`.
fn sorted(rows: &[Value]) -> Vec<String> {
    let mut rows: Vec<_> = rows.iter().map(Value::to_string).collect();
    rows.sort();
    rows
}

fn run(test: &Value, resources: &[Value]) -> Result<Vec<Value>, String> {
    let mut view = View::new(&test["view"].to_string())?;
    if let Some(columns) = test.get("expectColumns") {
        let columns: Vec<_> = list(columns).iter().filter_map(Value::as_str).collect();
        assert_eq!(view.csv_header(), columns.join(",") + "\n");
    }
    let mut found = Vec::new();
    for resource in resources {
        let rows = view.rows(&resource.to_string())?.ndjson();
        found.extend(rows.lines().map(|row| from_str::<Value>(row).unwrap()));
    }
    Ok(found)
}
