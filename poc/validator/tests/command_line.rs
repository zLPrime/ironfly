//! Runs the `validate` command the way a person would.

#![allow(clippy::unwrap_used)]

use std::{ffi::OsString, fs, path::Path, process::Command};

const PATIENT: &str = r#"{"resourceType":"Patient","active":true}"#;
const WRONG: &str = r#"{"resourceType":"Patient","active":"yes"}"#;

/// The exit code, what it prints and what it says went wrong.
fn validate(folder: &Path, args: &str) -> (i32, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_validate"));
    let command = command.args(args.split(' ')).current_dir(folder);
    let output = command.output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (
        output.status.code().unwrap(),
        text(output.stdout),
        text(output.stderr),
    )
}

#[test]
fn validates_a_folder_or_a_file() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("validate_command_line");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("in")).unwrap();
    let write = |file: &str, text: &str| fs::write(folder.join(file), text).unwrap();
    write("in/b.json", PATIENT);
    write("in/note.txt", "x");

    for (args, expected) in [
        ("", "usage: validate -i <file or folder>"),
        ("-i in -x out", "usage: "),
        ("-i none -o out", "none: "),
    ] {
        let (code, _, error) = validate(&folder, args);
        assert!(code == 2 && error.starts_with(expected), "{args}: {error}");
        assert!(!folder.join("out").exists());
    }

    // A warning isn't an error.
    let warning = "b.json: warning dom-6 Patient (line 1, column 1): A resource should have narrative for robust management\n";
    let left_out = "note.txt: left out, as it isn't .json\n";
    let result = validate(&folder, "-i in -o out/new");
    assert_eq!(result, (0, warning.into(), left_out.into()));
    let outcome = fs::read_to_string(folder.join("out/new/b.json")).unwrap();
    assert!(outcome.contains(r#""severity":"warning","code":"invariant""#));
    assert_eq!(validate(&folder, "-i in/b.json").1, warning);

    write("in/a.json", WRONG);
    let (code, issues, _) = validate(&folder, "-i in");
    let error = "a.json: error INVALID_TYPE Patient.active (line 1, column 36): not a boolean\n";
    assert_eq!((code, issues), (1, format!("{error}{warning}")));

    // What can't be read doesn't stop the others, and no file is overwritten.
    fs::write(folder.join("in/a.json"), [0xFF]).unwrap();
    let (code, issues, errors) = validate(&folder, "-i in -o in");
    assert!(code == 1 && issues.is_empty(), "{issues}");
    assert!(errors.contains("a.json: ") && errors.contains("b.json: "));
    assert_eq!(
        fs::read_to_string(folder.join("in/b.json")).unwrap(),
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
    let mut command = Command::new(env!("CARGO_BIN_EXE_validate"));
    let output = command.arg(&wrong).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
}
