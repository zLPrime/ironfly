//! Runs the `anonymize` command the way a person would.

#![allow(clippy::unwrap_used)]

use std::{ffi::OsString, fs, path::Path, process::Command};

const RULES: &str = r#"{"fhirPathRules":[{"path":"Patient.name","method":"redact"}]}"#;
const PATIENT: &str = r#"{"resourceType":"Patient","active":true,"name":[{"family":"A"}]}"#;

/// The exit code and what it says is wrong.
fn anonymize(folder: &Path, args: &str) -> (i32, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_anonymize"));
    let output = command
        .args(args.split(' '))
        .current_dir(folder)
        .output()
        .unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn anonymizes_a_folder() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("command_line");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("in")).unwrap();
    let write = |file: &str, text: &str| fs::write(folder.join(file), text).unwrap();
    write("rules.json", RULES);
    write("wrong.json", &RULES.replace("redact", "encrypt"));
    write("in/a.json", PATIENT);
    write("in/note.txt", "x");

    // Nothing starts with a wrong argument or rule.
    for (args, expected) in [
        ("-i in -o out", "usage: anonymize -i <folder>"),
        ("-i in -o out -x rules.json", "usage: "),
        ("-i in -o out -c none.json", "none.json: "),
        ("-i none -o out -c rules.json", "none: "),
        (
            "-i in -o out -c wrong.json",
            "wrong.json: {\"method\":\"encrypt\"",
        ),
    ] {
        let (code, error) = anonymize(&folder, args);
        assert!(code == 2 && error.starts_with(expected), "{args}: {error}");
        assert!(!folder.join("out").exists());
    }

    let (code, error) = anonymize(&folder, "-i in -o out/new -c rules.json");
    assert_eq!(
        (code, &*error),
        (0, "note.txt: left out, as it isn't .json\n")
    );
    let result = fs::read_to_string(folder.join("out/new/a.json")).unwrap();
    assert!(result.contains(r#""active":true"#) && !result.contains("family"));

    // An error in one file doesn't stop the others.
    write("in/0.json", r#"{"resourceType":"Patient","active":"yes"}"#);
    let (code, error) = anonymize(&folder, "-i in -o out/errors -c rules.json");
    assert!(code == 1 && error.contains("0.json: INVALID_TYPE Patient.active: not a boolean\n"));
    assert!(
        !folder.join("out/errors/0.json").exists() && folder.join("out/errors/a.json").exists()
    );

    // No file is overwritten, such as when both folders are the same.
    let (code, error) = anonymize(&folder, "-i in -o in -c rules.json");
    assert!(code == 1 && error.contains("a.json: "), "{error}");
    assert_eq!(
        fs::read_to_string(folder.join("in/a.json")).unwrap(),
        PATIENT
    );
}

/// Both systems allow such an argument.
#[test]
fn an_argument_that_is_not_unicode_is_wrong() {
    #[cfg(windows)]
    let wrong: OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0xD800]);
    #[cfg(unix)]
    let wrong: OsString = std::os::unix::ffi::OsStringExt::from_vec(vec![0xFF]);
    for (program, usage) in [
        (env!("CARGO_BIN_EXE_anonymize"), "usage: anonymize"),
        (env!("CARGO_BIN_EXE_page"), "usage: page"),
    ] {
        let output = Command::new(program).arg(&wrong).output().unwrap();
        let error = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(2), "{error}");
        assert!(error.starts_with(usage), "{error}");
    }
}
