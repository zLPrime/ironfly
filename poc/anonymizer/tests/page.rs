//! Starts the page's server and talks to it as a browser would, or as another site would try to.

#![allow(clippy::indexing_slicing, clippy::string_slice, clippy::unwrap_used)]

use serde_json::json;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::{Child, Command, Stdio},
};

const RULES: &str = r#"{"fhirPathRules":[{"path":"Patient.name","method":"redact"}]}"#;
const PATIENT: &str = r#"{"resourceType":"Patient","active":true,"name":[{"family":"A"}]}"#;

struct Page {
    server: Child,
    folder: PathBuf,
    /// `127.0.0.1:50123`.
    host: String,
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

const SAME: &str = "./anonymize.exe -i {input} -o {output} -c {rules}";

/// Beside Ironfly it has `command`, such as the command line itself, or another page, which is stuck.
fn page(name: &str, command: &str, seconds: &str) -> Page {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&folder).unwrap();
    // A command can't have spaces, but the path to this repository could.
    for (program, name) in [
        (env!("CARGO_BIN_EXE_anonymize"), "anonymize.exe"),
        (env!("CARGO_BIN_EXE_page"), "stuck.exe"),
    ] {
        fs::copy(program, folder.join(name)).unwrap();
    }
    let tools = format!("# tool | command\nother | {command}\nsecond | {SAME}\n");
    fs::write(folder.join("tools.txt"), tools).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_page"));
    let command = command
        .args(["0", "tools.txt", seconds])
        .current_dir(&folder);
    let mut server = command.stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    let stdout = server.stdout.take().unwrap();
    BufReader::new(stdout).read_line(&mut line).unwrap();
    let host = line.trim().strip_prefix("http://").unwrap().into();
    Page {
        server,
        folder,
        host,
    }
}

impl Page {
    /// The status, and the answer.
    fn send(&self, request: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(&self.host).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        (answer[9..12].parse().unwrap(), answer)
    }

    fn post(&self, headers: &str, body: &str) -> (u16, String) {
        let length = body.len();
        self.send(&format!(
            "POST /run HTTP/1.1\r\n{headers}Content-Length: {length}\r\n\r\n{body}"
        ))
    }

    fn run(&self, tool: &str, rules: &str, input: &str) -> (u16, String) {
        let body = json!({"tool": tool, "rules": rules, "input": input}).to_string();
        let headers = format!("Host: {0}\r\nOrigin: http://{0}\r\n", self.host);
        let (status, answer) = self.post(&headers, &body);
        (status, answer.split_once("\r\n\r\n").unwrap().1.into())
    }
}

#[test]
fn a_tool_runs_beside_ironfly() {
    let page = page("runs", SAME, "30");
    let (status, answer) = page.send(&format!("GET / HTTP/1.1\r\nHost: {}\r\n\r\n", page.host));
    assert_eq!(status, 200);
    assert!(answer.contains("Content-Security-Policy: default-src 'self' 'unsafe-inline'\r\n"));
    assert!(answer.contains("Content-Type: text/html; charset=utf-8\r\n"));
    assert!(answer.contains("Cache-Control: no-store\r\n"));
    assert!(!answer.contains("src=") && !answer.contains("url(") && !answer.contains("<link"));
    assert!(answer.contains(r#"<span id="tool">other</span>"#));

    let ours = page.run("ironfly", RULES, PATIENT);
    assert!(ours.0 == 200 && ours.1.contains("REDACTED") && !ours.1.contains("family"));
    assert_eq!(page.run("other", RULES, PATIENT), ours);
    for (tool, rules, input, expected) in [
        (
            "ironfly",
            RULES,
            r#"{"resourceType":"Patient","active":1}"#,
            "INVALID_TYPE Patient.active",
        ),
        ("ironfly", "{}", PATIENT, "no fhirPathRules"),
        (
            "other",
            RULES,
            r#"{"resourceType":"Patient","active":1}"#,
            "INVALID_TYPE Patient.active",
        ),
        // Only the name of the first in the file, never a command.
        ("second", RULES, PATIENT, "no tool second"),
        (SAME, RULES, PATIENT, "no tool ./anonymize.exe -i {input}"),
    ] {
        let (status, answer) = page.run(tool, rules, input);
        assert!(status == 422 && answer.contains(expected), "{answer}");
        // They can hold data of real patients.
        let files = fs::read_dir(page.folder.join("target")).unwrap().count();
        assert_eq!(files, 0, "{tool}");
    }
}

#[test]
fn a_tool_that_fails_says_why() {
    for (name, command, expected) in [
        ("silent", "./anonymize.exe", "usage: anonymize"),
        (
            "missing",
            "./no-such-program {input}",
            "./no-such-program: ",
        ),
    ] {
        let page = page(name, command, "30");
        let (status, answer) = page.run("other", RULES, PATIENT);
        assert!(status == 422 && answer.contains(expected), "{answer}");
        assert_eq!(page.run("ironfly", RULES, PATIENT).0, 200);
    }
}

#[test]
fn a_stuck_tool_is_stopped() {
    let page = page("stuck", "./stuck.exe 0 tools.txt", "1");
    let (status, answer) = page.run("other", RULES, PATIENT);
    assert_eq!(status, 422);
    assert_eq!(answer, "took too long, so it was stopped after 1 s");
    let files = fs::read_dir(page.folder.join("target")).unwrap().count();
    assert_eq!(files, 0);
    // Windows refuses this while it runs.
    fs::remove_file(page.folder.join("stuck.exe")).unwrap();
}

/// Another site could otherwise read patient data, or start tools: by its own address made to point here, or by a form.
#[test]
fn other_sites_are_refused() {
    let page = page("refused", SAME, "30");
    let host = &page.host;
    let port = host.split_once(':').unwrap().1;
    for (headers, status) in [
        (format!("Host: {host}\r\n"), 200),
        (format!("Host: localhost:{port}\r\n"), 200),
        (format!("Host: example.org:{port}\r\n"), 403),
        ("Host: 127.0.0.1\r\n".into(), 403),
        (String::new(), 403),
        (format!("Host: {host}\r\nHost: example.org\r\n"), 403),
        (
            format!("Host: {host}\r\nOrigin: http://example.org\r\n"),
            403,
        ),
    ] {
        let request = format!("GET / HTTP/1.1\r\n{headers}\r\n");
        assert_eq!(page.send(&request).0, status, "{headers}");
    }
    let body = json!({"tool": "ironfly", "rules": RULES, "input": PATIENT}).to_string();
    for (origin, status) in [
        (format!("Origin: http://{host}\r\n"), 200),
        (String::new(), 403),
        ("Origin: null\r\n".into(), 403),
        ("Origin: http://example.org\r\n".into(), 403),
        ("Origin: http://127.0.0.1\r\n".into(), 403),
    ] {
        let headers = format!("Host: {host}\r\n{origin}");
        assert_eq!(page.post(&headers, &body).0, status, "{origin}");
    }
}

#[test]
fn wrong_requests_are_refused() {
    let page = page("wrong", SAME, "30");
    let ours = format!("Host: {0}\r\nOrigin: http://{0}\r\n", page.host);
    for (request, status) in [
        ("nonsense\r\n\r\n".into(), 400),
        (format!("GET /other HTTP/1.1\r\n{ours}\r\n"), 404),
        (format!("PUT / HTTP/1.1\r\n{ours}\r\n"), 404),
        (format!("POST /run HTTP/1.1\r\n{ours}\r\n"), 422),
        (
            format!("POST /run HTTP/1.1\r\n{ours}Content-Length: x\r\n\r\n"),
            400,
        ),
        // Without waiting for all of it.
        (
            format!("POST /run HTTP/1.1\r\n{ours}Content-Length: 99999999999\r\n\r\n"),
            400,
        ),
    ] {
        assert_eq!(page.send(&request).0, status, "{request}");
    }
    assert_eq!(page.post(&ours, "{}").0, 422);
}
