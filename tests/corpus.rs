//! Runs every case in `tests/corpus/cases.txt`. See `docs/test-stand.md`.
//! Given a folder, such as `cargo test --test corpus -- target/r4/examples`, round-trips every JSON file in it.
//! With `--extract` before the folder, prints values of each Observation for `tests/examples.cs` to compare with Firely.

#![allow(clippy::indexing_slicing, clippy::panic, clippy::unwrap_used)]

use ironfly::{DateTime, Element, Resource};
use serde_json::{from_str, value::RawValue};
use std::{collections::BTreeMap, fs, path::Path, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag, folder] if flag == "--extract" => return extract_all(Path::new(folder)),
        [folder] => return round_trip_all(Path::new(folder)),
        _ => {}
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let mut unlisted = Vec::new();
    list_files(&dir, "", &mut unlisted);

    let (mut passed, mut todo, mut failed) = (0, 0, 0);
    for line in read(&dir.join("cases.txt")).lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (is_todo, case) = match line.strip_prefix("todo ") {
            Some(case) => (true, case),
            None => (false, line),
        };
        let fields: Vec<_> = case.split('|').map(str::trim).collect();
        let [file, expect, _source, _checks] = fields[..] else {
            panic!("cases.txt: expected 4 columns: {line}");
        };
        let Some(index) = unlisted.iter().position(|f| f == file) else {
            panic!("cases.txt: missing or listed twice: {file}");
        };
        unlisted.remove(index);

        match (is_todo, run(&dir, file, expect)) {
            (false, Ok(())) => {
                passed += 1;
                println!("ok    {file}");
            }
            (true, Err(_)) => {
                todo += 1;
                println!("todo  {file}");
            }
            (false, Err(why)) => {
                failed += 1;
                println!("FAIL  {file}: {why}");
            }
            (true, Ok(())) => {
                failed += 1;
                println!("FAIL  {file}: passes, so remove its todo");
            }
        }
    }
    for file in &unlisted {
        failed += 1;
        println!("FAIL  {file}: not in cases.txt");
    }

    println!("\n{passed} passed, {todo} todo, {failed} failed");
    ExitCode::from(u8::from(failed > 0))
}

fn round_trip_all(dir: &Path) -> ExitCode {
    let mut files = Vec::new();
    list_files(dir, "", &mut files);
    files.sort();
    let mut failed = 0;
    for file in &files {
        match run(dir, file, "ok") {
            Ok(()) => println!("ok    {file}"),
            Err(why) => {
                failed += 1;
                println!("FAIL  {file}: {why}");
            }
        }
    }
    println!("\n{} passed, {failed} failed", files.len() - failed);
    ExitCode::from(u8::from(failed > 0))
}

/// `file.json: Observation code=system|code value=Quantity 185.50 lbs effective=dateTime 2016 3 28 9 30 10 250 60 subject=Patient/1`
/// for each Observation in each file that parses, nested ones too.
fn extract_all(dir: &Path) -> ExitCode {
    let mut files = Vec::new();
    list_files(dir, "", &mut files);
    files.sort();
    for file in &files {
        let Ok(resource) = ironfly::parse(&read(&dir.join(file))) else {
            continue; // The round-trip reports it.
        };
        let mut lines = Vec::new();
        observations(&resource, &mut lines);
        for line in lines {
            println!("{file}: {line}");
        }
    }
    ExitCode::SUCCESS
}

fn observations(resource: &Resource, lines: &mut Vec<String>) {
    if resource.resource_type() == "Observation" {
        lines.push(observation(resource));
    }
    let mut elements: Vec<&Element> = resource.children().collect();
    while let Some(element) = elements.pop() {
        match element.resource() {
            Some(nested) => observations(nested, lines),
            None => elements.extend(element.children()),
        }
    }
}

fn observation(resource: &Resource) -> String {
    let text = |e: Option<&Element>| e.and_then(Element::text).unwrap_or_default().into_owned();
    let codings = resource
        .get("code")
        .into_iter()
        .flat_map(|c| c.all("coding"));
    let codes: Vec<_> = codings
        .map(|c| format!("{}|{}", text(c.get("system")), text(c.get("code"))))
        .collect();
    let value = match resource.get("value[x]") {
        Some(v) if v.type_name() == "Quantity" => {
            format!("Quantity {} {}", text(v.get("value")), text(v.get("unit")))
        }
        Some(v) => v.type_name().into(),
        None => String::new(),
    };
    let effective = match resource.get("effective[x]") {
        Some(e) => format!(
            "{} {}",
            e.type_name(),
            e.as_date_time().map(date).unwrap_or_default()
        ),
        None => String::new(),
    };
    let subject = text(resource.get("subject").and_then(|s| s.get("reference")));
    let codes = codes.join(",");
    format!("Observation code={codes} value={value} effective={effective} subject={subject}")
}

/// `2016 3 28 9 30 10 250 60`, with `-` for what the text doesn't have. Firely keeps only milliseconds.
fn date(date: DateTime) -> String {
    let time = date.time;
    let fraction = time.map(|t| t.fraction).filter(|f| !f.is_empty());
    let millis = fraction.map(|f| format!("{f:0<3}").get(..3).unwrap().parse().unwrap());
    let fields = [
        Some(i32::from(date.year)),
        date.month.map(i32::from),
        date.day.map(i32::from),
        time.map(|t| i32::from(t.hour)),
        time.map(|t| i32::from(t.minute)),
        time.map(|t| i32::from(t.second)),
        millis,
        time.and_then(|t| t.offset).map(i32::from),
    ];
    let fields = fields.map(|f| f.map_or("-".into(), |n| n.to_string()));
    fields.join(" ")
}

fn run(dir: &Path, file: &str, expect: &str) -> Result<(), String> {
    let json = read(&dir.join(file));
    // Official examples have no tree, only a round-trip.
    let has_tree = dir.ends_with("tests/corpus") && !file.starts_with("official/");
    let tree = (expect == "ok" && has_tree).then(|| read(&dir.join(file).with_extension("tree")));

    match ironfly::parse(&json) {
        Err(errors) => {
            let got: Vec<_> = errors
                .iter()
                .map(|e| format!("{} {}", e.category, e.path))
                .collect();
            if got.iter().map(|e| e.trim_end()).eq(expect.split(", ")) {
                return Ok(());
            }
            let messages: Vec<_> = errors.iter().map(|e| e.message.as_str()).collect();
            Err(format!(
                "expected {expect}, got {}: {}",
                got.join(", "),
                messages.join(", ")
            ))
        }
        Ok(_) if expect != "ok" => Err(format!("expected {expect}, got ok")),
        Ok(resource) => {
            let written = resource.to_json();
            if !same_json(&json, &written) {
                return Err(format!("round-trip changed it to\n{written}"));
            }
            match (tree, resource.to_string()) {
                (Some(tree), got) if tree != got => Err(format!("wrong tree\n{got}")),
                _ => Ok(()),
            }
        }
    }
}

/// Ignores property order and whitespace, but not number text.
fn same_json(a: &str, b: &str) -> bool {
    type Object<'a> = BTreeMap<String, &'a RawValue>;
    if let (Ok(a), Ok(b)) = (from_str::<Object>(a), from_str::<Object>(b)) {
        return a.len() == b.len()
            && a.iter()
                .all(|(key, a)| b.get(key).is_some_and(|b| same_json(a.get(), b.get())));
    }
    if let (Ok(a), Ok(b)) = (from_str::<Vec<&RawValue>>(a), from_str::<Vec<&RawValue>>(b)) {
        return a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_json(a.get(), b.get()));
    }
    if let (Ok(a), Ok(b)) = (from_str::<String>(a), from_str::<String>(b)) {
        return a == b;
    }
    a == b
}

/// Lists JSON files as paths relative to the corpus, such as `patient/minimal.json`.
fn list_files(dir: &Path, prefix: &str, found: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            list_files(&entry.path(), &format!("{name}/"), found);
        } else if name.ends_with(".json") {
            found.push(name);
        }
    }
}

fn read(file: &Path) -> String {
    fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
}
