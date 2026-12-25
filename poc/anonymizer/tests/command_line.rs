//! Runs the `anonymize` command the way a person would.

#![allow(clippy::unwrap_used)]

use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

const RULES: &str = r#"{"fhirPathRules":[{"path":"Patient.name","method":"redact"}]}"#;
const PATIENT: &str = r#"{"resourceType":"Patient","active":true,"name":[{"family":"A"}]}"#;

/// A new folder with `rules.json`, and these files in `in`.
fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("in")).unwrap();
    fs::write(folder.join("rules.json"), RULES).unwrap();
    for (file, text) in files {
        fs::write(folder.join("in").join(file), text).unwrap();
    }
    folder
}

fn anonymize(folder: &PathBuf, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_anonymize"));
    command.args(args).current_dir(folder).output().unwrap()
}

const ARGS: [&str; 6] = ["-i", "in", "-o", "out/new", "-c", "rules.json"];

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn writes_each_file_to_the_output_folder() {
    let folder = folder(
        "writes",
        &[("a.json", PATIENT), ("b.json", PATIENT), ("c.txt", "x")],
    );
    let output = anonymize(&folder, &ARGS);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stderr(&output), "c.txt: left out, as it isn't .json\n");
    for file in ["a.json", "b.json"] {
        let text = fs::read_to_string(folder.join("out/new").join(file)).unwrap();
        assert!(
            text.contains(r#""active":true"#) && !text.contains("family"),
            "{text}"
        );
    }
    assert!(!folder.join("out/new/c.txt").exists());
}

#[test]
fn a_file_with_an_error_does_not_stop_the_others() {
    let wrong = r#"{"resourceType":"Patient","active":"yes"}"#;
    let folder = folder("errors", &[("a.json", wrong), ("b.json", PATIENT)]);
    let output = anonymize(&folder, &ARGS);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr(&output),
        "a.json: INVALID_TYPE Patient.active: not a boolean\n"
    );
    assert!(!folder.join("out/new/a.json").exists());
    assert!(folder.join("out/new/b.json").exists());
}

/// Not even its own: the old result could have come from other rules.
#[test]
fn never_overwrites_a_file() {
    let folder = folder("overwrites", &[("a.json", PATIENT)]);
    let output = anonymize(&folder, &["-i", "in", "-o", "in", "-c", "rules.json"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).starts_with("a.json: "),
        "{}",
        stderr(&output)
    );
    assert_eq!(
        fs::read_to_string(folder.join("in/a.json")).unwrap(),
        PATIENT
    );
}

#[test]
fn says_what_is_wrong_before_it_writes_anything() {
    let folder = folder("usage", &[("a.json", PATIENT)]);
    fs::write(
        folder.join("wrong.json"),
        RULES.replace("redact", "encrypt"),
    )
    .unwrap();
    fs::create_dir(folder.join("empty")).unwrap();
    for (args, error) in [
        (
            &ARGS[..4],
            "usage: anonymize -i <folder> -o <folder> -c <rules file>",
        ),
        (&["-i", "in", "-o", "out", "-x", "y"], "usage: "),
        (&["-i", "in", "-o", "out", "-c", "none.json"], "none.json: "),
        (
            &["-i", "in", "-o", "out", "-c", "wrong.json"],
            "wrong.json: fhirPathRules[0]: method encrypt isn't supported",
        ),
        (&["-i", "none", "-o", "out", "-c", "rules.json"], "none: "),
        (
            &["-i", "empty", "-o", "out", "-c", "rules.json"],
            "empty: no .json files",
        ),
    ] {
        let output = anonymize(&folder, args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            stderr(&output).starts_with(error),
            "{args:?}: {}",
            stderr(&output)
        );
        assert!(!folder.join("out").exists());
    }
}
