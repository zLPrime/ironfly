//! Runs the `validate` command the way a person would.

#![allow(clippy::indexing_slicing, clippy::unwrap_used)]

use serde_json::{Value, json};
use std::{
    ffi::OsString,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::Path,
    process::Command,
    sync::mpsc::{Receiver, channel},
};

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
        ("-i in -tx", "usage: "),
        ("-tx http://localhost -i in", "usage: "),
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

/// A terminology server on this computer. Gives its address, and the path and body of each request.
fn serve(
    status: &'static str,
    answer: fn(&Value) -> String,
) -> (String, Receiver<(String, Value)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/r4", listener.local_addr().unwrap());
    let (sender, requests) = channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = BufReader::new(stream.unwrap());
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                stream.read_line(&mut head).unwrap();
            }
            let lower = head.to_lowercase();
            let (_, length) = lower.split_once("content-length: ").unwrap();
            let length = length.lines().next().unwrap().parse().unwrap();
            let mut body = vec![0; length];
            stream.read_exact(&mut body).unwrap();
            let body = serde_json::from_slice(&body).unwrap();
            let text = answer(&body);
            let path = head.split(' ').nth(1).unwrap().to_string();
            // The test may not look.
            let _ = sender.send((path, body));
            let length = text.len();
            let head =
                format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close");
            write!(stream.get_mut(), "{head}\r\n\r\n{text}").unwrap();
        }
    });
    (address, requests)
}

/// Only the code `wrong` is.
fn answer(request: &Value) -> String {
    let questions = request["parameter"].as_array().unwrap().iter();
    let answers = questions.map(|question| {
        let is_wrong = question.to_string().contains(r#""valueCode":"wrong""#);
        let mut answer = json!([{"name": "result", "valueBoolean": !is_wrong}]);
        if is_wrong {
            answer = json!([{"name": "result", "valueBoolean": false}, {"name": "message", "valueString": "No such code"}]);
        }
        json!({"name": "validation", "resource": {"resourceType": "Parameters", "parameter": answer}})
    });
    json!({"resourceType": "Parameters", "parameter": answers.collect::<Vec<_>>()}).to_string()
}

#[test]
fn asks_a_terminology_server() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("validate_terminology");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("in")).unwrap();
    let patient = |code: &str| {
        format!(
            r#"{{"resourceType":"Patient","photo":[{{"contentType":"image/png"}}],"maritalStatus":{{"coding":[{{"system":"http://example.org/é","code":"{code}"}}]}}}}"#
        )
    };
    let write = |file: &str, text: &str| fs::write(folder.join("in").join(file), text).unwrap();
    write("a.json", &patient("right"));
    write("b.json", &patient("right"));
    write("c.json", "{");
    write("d.txt", &patient("not asked"));

    // Without a server, nothing is asked.
    let (_, issues, _) = validate(&folder, "-i in/a.json");
    assert_eq!(issues.matches("UNCHECKED_CODES").count(), 2, "{issues}");

    let (server, requests) = serve("200 OK", answer);
    let (code, issues, error) = validate(&folder, &format!("-i in -tx {server}"));
    assert!(code == 1 && !issues.contains("_CODE"), "{issues}{error}");
    let requests: Vec<_> = requests.try_iter().collect();
    let paths: Vec<_> = requests.iter().map(|(path, _)| &**path).collect();
    let expected = [
        "/r4/CodeSystem/$batch-validate-code",
        "/r4/ValueSet/$batch-validate-code",
    ];
    assert_eq!(paths, expected);
    // Each question once, though both files have it.
    for (_, body) in &requests {
        assert_eq!(body["parameter"].as_array().unwrap().len(), 1, "{body}");
    }
    let system = &requests[0].1["parameter"][0]["resource"]["parameter"][0]["valueUri"];
    assert_eq!(system, "http://example.org/é");

    write("b.json", &patient("wrong"));
    // A slash at the end is fine.
    let args = format!("-i in/b.json -o out -tx {server}/");
    let (code, issues, _) = validate(&folder, &args);
    assert!(code == 1 && issues.contains("error INVALID_CODE Patient.maritalStatus.coding[0] "));
    let outcome = fs::read_to_string(folder.join("out/b.json")).unwrap();
    assert!(outcome.contains("No such code"), "{outcome}");
}

#[test]
fn a_failing_terminology_server_stops_it() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("validate_failing_server");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let json = r#"{"resourceType":"Patient","photo":[{"contentType":"image/png"}]}"#;
    fs::write(folder.join("a.json"), json).unwrap();

    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let closed_address = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let too_few = |_: &Value| r#"{"resourceType":"Parameters"}"#.to_string();
    for (server, expected) in [
        (serve("500 Internal Server Error", answer).0, "500"),
        (serve("200 OK", |_| "<html>".into()).0, "MALFORMED_JSON"),
        (serve("200 OK", too_few).0, "0 answers to 1 questions"),
        (closed_address, "curl: "),
    ] {
        let args = format!("-i a.json -o out -tx {server}");
        let (code, issues, error) = validate(&folder, &args);
        assert!(code == 2 && issues.is_empty(), "{issues}");
        let is_clear = error.starts_with(&server) && error.contains(expected);
        assert!(is_clear, "{expected}: {error}");
        assert!(!folder.join("out").exists());
    }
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
