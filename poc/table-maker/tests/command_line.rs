//! Runs the `tabulate` command the way a person would.

#![allow(clippy::unwrap_used)]

use std::{fs, path::Path, process::Command};

const VIEW: &str = r#"{"resource":"Patient","select":[{"column":[{"name":"id","path":"id"}]}]}"#;

fn patient(id: &str) -> String {
    format!(r#"{{"resourceType":"Patient","id":"{id}"}}"#)
}

/// The exit code and what it says is wrong.
fn tabulate(folder: &Path, args: &str) -> (i32, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tabulate"));
    let command = command.args(args.split(' ')).current_dir(folder);
    let output = command.output().unwrap();
    let error = String::from_utf8(output.stderr).unwrap();
    (output.status.code().unwrap(), error)
}

#[test]
fn makes_one_table_of_a_folder() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("table_maker");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("in")).unwrap();
    let write = |file: &str, text: &str| fs::write(folder.join(file), text).unwrap();
    let read = |file: &str| fs::read_to_string(folder.join(file)).unwrap();
    write("view.json", VIEW);
    write("wrong.json", &VIEW.replace("Patient", "Pateint"));
    write("in/b.JSON", &patient("1"));
    write(
        "in/a.ndjson",
        &format!("{}\r\n\n{}", patient("2"), patient("3")),
    );
    write("in/note.txt", "x");

    // Nothing starts with a wrong argument or view.
    for (args, expected) in [
        ("-i in", "usage: tabulate -i <file or folder>"),
        ("-i in -o a.csv -x view.json", "usage: "),
        ("-i in -o a.csv -v none.json", "none.json: "),
        ("-i none -o a.csv -v view.json", "none: "),
        ("-i in -o a.txt -v view.json", "a.txt: "),
        // The only input.
        ("-i in/note.txt -o a.csv -v view.json", "in/note.txt: "),
        (
            "-i in -o a.csv -v wrong.json",
            "wrong.json: resource: R4 has no Pateint",
        ),
    ] {
        let (code, error) = tabulate(&folder, args);
        assert!(code == 2 && error.starts_with(expected), "{args}: {error}");
        assert!(!folder.join("a.csv").exists());
    }

    let note = "note.txt: left out, as it isn't .json or .ndjson\n";
    let result = tabulate(&folder, "-i in -o a.csv -v view.json");
    assert_eq!(result, (0, note.into()));
    assert_eq!(read("a.csv"), "id\n2\n3\n1\n");

    let result = tabulate(&folder, "-i in/b.JSON -o b.ndjson -v view.json");
    assert_eq!(result, (0, String::new()));
    assert_eq!(read("b.ndjson"), "{\"id\":\"1\"}\n");

    // No file is overwritten.
    let (code, error) = tabulate(&folder, "-i in/a.ndjson -o a.csv -v view.json");
    assert!(code == 2 && error.starts_with("a.csv: "), "{error}");
    assert_eq!(read("a.csv"), "id\n2\n3\n1\n");

    // An error in one resource doesn't stop the others, not even in the same file.
    let wrong = r#"{"resourceType":"Patient","active":"yes"}"#;
    write("in/0.json", wrong);
    write(
        "in/a.ndjson",
        &format!("{}\n{wrong}\n{}\n", patient("2"), patient("3")),
    );
    let (code, error) = tabulate(&folder, "-i in -o c.csv -v view.json");
    let why = "INVALID_TYPE Patient.active: not a boolean\n";
    assert_eq!(
        (code, error),
        (1, format!("{note}0.json: {why}a.ndjson:2: {why}"))
    );
    assert_eq!(read("c.csv"), "id\n2\n3\n1\n");

    // Nor does a line that isn't text.
    let lines = [b"\xff\n", patient("4").as_bytes()].concat();
    fs::write(folder.join("in/a.ndjson"), lines).unwrap();
    let (code, error) = tabulate(&folder, "-i in/a.ndjson -o d.csv -v view.json");
    assert!(code == 1 && error.starts_with("a.ndjson:1: "), "{error}");
    assert_eq!(read("d.csv"), "id\n4\n");

    // On Linux, a folder opens like a file, but each read of it fails.
    fs::create_dir(folder.join("in/z.ndjson")).unwrap();
    let (code, error) = tabulate(&folder, "-i in -o e.csv -v view.json");
    assert!(code == 1 && error.contains("\nz.ndjson"), "{error}");
}
