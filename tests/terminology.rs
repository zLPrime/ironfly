//! Runs every case in `tests/terminology/cases.txt` through `validate_with`. See `docs/test-stand.md`.
//! `tests/terminology.cs` asks a real server instead, and needs two more modes:
//! - `--questions folder` prints each question about each file in a folder: the file, value set, system, version and code, with tabs between.
//! - `--answers answers.txt folder` reads such lines, with `valid`, `invalid` or `unknown` instead of the file, and prints the errors of each file.

#![allow(clippy::indexing_slicing, clippy::panic, clippy::unwrap_used)]

use ironfly::{Answer, Question, Resource};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::Path,
    process::ExitCode,
};

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag, folder] if flag == "--questions" => print_questions(Path::new(folder)),
        [flag, answers, folder] if flag == "--answers" => print_errors(answers, Path::new(folder)),
        _ => return run_cases(),
    }
    ExitCode::SUCCESS
}

fn run_cases() -> ExitCode {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/terminology");
    let codes = read(&dir.join("codes.txt"));
    let known: HashMap<&str, Vec<&str>> = codes
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.split_once("  ").unwrap())
        .map(|(url, codes)| (url, codes.split(' ').collect()))
        .collect();
    let answer = |q: &Question| {
        let url = q.value_set.as_ref().unwrap_or(&q.system);
        match known.get(url.as_str()) {
            Some(codes) if codes.contains(&q.code.as_str()) => Answer::Valid,
            Some(_) => Answer::Invalid(format!("{} isn't in {url}", q.code)),
            None => Answer::Unknown,
        }
    };

    let mut unlisted = files(&dir);
    let mut failed = 0;
    let cases = read(&dir.join("cases.txt"));
    let cases = cases.lines().filter(|l| !l.starts_with('#'));
    let mut count = 0;
    for line in cases {
        count += 1;
        let fields: Vec<_> = line.split('|').map(str::trim).collect();
        let [file, expect, _source, _checks] = fields[..] else {
            panic!("cases.txt: expected 4 columns: {line}");
        };
        assert!(unlisted.remove(file), "missing or listed twice: {file}");
        let got = errors(&parse(&dir, file).unwrap(), answer);
        if got == expect {
            println!("ok    {file}");
        } else {
            failed += 1;
            println!("FAIL  {file}: expected {expect}, got {got}");
        }
    }
    assert!(unlisted.is_empty(), "not in cases.txt: {unlisted:?}");
    println!("\n{} passed, {failed} failed", count - failed);
    ExitCode::from(u8::from(failed > 0))
}

fn print_questions(dir: &Path) {
    for file in files(dir) {
        let Some(resource) = parse(dir, &file) else {
            continue;
        };
        let mut lines = BTreeSet::new();
        // Whatever the answers, the questions are the same.
        let _ = resource.validate_with(|question| {
            lines.insert(line(question));
            Answer::Unknown
        });
        for line in lines {
            println!("{file}\t{line}");
        }
    }
}

fn print_errors(answers: &str, dir: &Path) {
    let answers = read(Path::new(answers));
    let answers: HashMap<_, _> = answers
        .lines()
        .map(|l| l.split_once('\t').unwrap())
        .map(|(answer, question)| (question, answer))
        .collect();
    let answer = |q: &Question| match answers[line(q).as_str()] {
        "valid" => Answer::Valid,
        "invalid" => Answer::Invalid(String::new()),
        _ => Answer::Unknown,
    };
    for file in files(dir) {
        if let Some(resource) = parse(dir, &file) {
            println!("{file}: {}", errors(&resource, answer));
        }
    }
}

fn line(q: &Question) -> String {
    let or_empty = |text: &Option<String>| text.clone().unwrap_or_default();
    let (value_set, version) = (or_empty(&q.value_set), or_empty(&q.version));
    [&value_set, &q.system, &version, &q.code]
        .map(|text| text.replace(['\t', '\n', '\r'], " "))
        .join("\t")
}

/// Such as `INVALID_CODE Observation.code.coding[0]`, or `ok`.
fn errors(resource: &Resource, answer: impl FnMut(&Question) -> Answer) -> String {
    match resource.validate_with(answer) {
        Ok(()) => "ok".into(),
        Err(errors) => {
            let errors = errors.iter().map(|e| format!("{} {}", e.category, e.path));
            errors.collect::<Vec<_>>().join(", ")
        }
    }
}

/// `None` for a file that isn't a resource: the other suites report those.
fn parse(dir: &Path, file: &str) -> Option<Resource> {
    ironfly::parse(&read(&dir.join(file))).ok()
}

/// The names of the JSON files in a folder, sorted.
fn files(dir: &Path) -> BTreeSet<String> {
    let names = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name());
    let names = names.map(|n| n.into_string().unwrap());
    names.filter(|n| n.ends_with(".json")).collect()
}

fn read(file: &Path) -> String {
    fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
}
