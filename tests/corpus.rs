//! Runs every case in `tests/corpus/cases.txt`. See `docs/test-stand.md`.
//! Given a folder, such as `cargo test --test corpus -- target/r4/examples`, round-trips every JSON file in it.

#![allow(clippy::indexing_slicing, clippy::panic, clippy::unwrap_used)]

use serde_json::{from_str, value::RawValue};
use std::{collections::BTreeMap, fs, path::Path, process::ExitCode};

fn main() -> ExitCode {
    if let Some(folder) = std::env::args().nth(1) {
        return round_trip_all(Path::new(&folder));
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

fn run(dir: &Path, file: &str, expect: &str) -> Result<(), String> {
    let json = read(&dir.join(file));
    // Official examples have no tree, only a round-trip.
    let has_tree = dir.ends_with("tests/corpus") && !file.starts_with("official/");
    let tree = (expect == "ok" && has_tree).then(|| read(&dir.join(file).with_extension("tree")));

    match ironfly::parse(&json) {
        Err(e) => {
            let errors = std::slice::from_ref(&e);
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
