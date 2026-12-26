//! Runs the examples the way a person would: `parse.rs` from a file and from stdin, and `redact.rs`.

#![allow(clippy::unwrap_used)]

use std::io::Write;
use std::process::{Command, Output, Stdio};

fn parse(args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--example", "parse", "--"])
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn prints_the_tree_of_a_file() {
    let output = parse(&["tests/corpus/array/many-items.json"], "");
    let tree = std::fs::read_to_string("tests/corpus/array/many-items.tree").unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), tree);
}

#[test]
fn redact_removes_every_name() {
    let mut command = Command::new(env!("CARGO"));
    command.args(["run", "--quiet", "--example", "redact"]);
    let output = command.current_dir(env!("CARGO_MANIFEST_DIR")).output();
    assert_eq!(
        String::from_utf8(output.unwrap().stdout).unwrap().trim(),
        r#"{"resourceType":"Patient","contact":[{"gender":"female"}],"birthDate":"1974-12-25"}"#
    );
}

#[test]
fn reads_stdin_without_a_path() {
    let output = parse(&[], r#"{"resourceType":"Patient","active":true}"#);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "Patient\n  active: boolean = true\n"
    );
}

#[test]
fn prints_every_error() {
    let json = r#"{"resourceType":"Patient","active":"yes","birthDate":"yesterday"}"#;
    let output = parse(&[], json);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stdout, b"");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(stderr.lines().count(), 2);
    assert!(stderr.contains("INVALID_PRIMITIVE Patient.birthDate: not a valid date\n"));
}

#[test]
fn prints_an_error_without_a_path() {
    let output = parse(&[], "[");
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("MALFORMED_JSON: "), "{stderr}");
}

#[test]
fn fails_on_a_missing_file() {
    let output = parse(&["no-such-file.json"], "");
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("no-such-file.json")
    );
}
