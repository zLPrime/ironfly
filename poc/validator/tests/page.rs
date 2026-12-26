//! Starts the page's server and talks to it as a browser would. The anonymizer's tests cover what both pages share.

#![allow(clippy::indexing_slicing, clippy::string_slice, clippy::unwrap_used)]

use ironfly_validator::{Answers, outcome, validate};
use serde_json::json;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::{Child, Command, Stdio},
};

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

/// Beside Ironfly it has its own command line, which fails if the resource has errors.
fn page(name: &str) -> Page {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&folder).unwrap();
    // A command can't have spaces, but the path to this repository could.
    fs::copy(env!("CARGO_BIN_EXE_validate"), folder.join("other.exe")).unwrap();
    let tools = "other | ./other.exe -i {input} -o {output}\n";
    fs::write(folder.join("tools.txt"), tools).unwrap();
    let mut server = Command::new(env!("CARGO_BIN_EXE_validate-page"))
        .args(["0", "tools.txt"])
        .current_dir(&folder)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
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
    /// The status, and the answer without its headers.
    fn send(&self, request: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(&self.host).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        (head[9..12].parse().unwrap(), body.into())
    }

    fn post(&self, origin: &str, body: &str) -> (u16, String) {
        let (host, length) = (&self.host, body.len());
        self.send(&format!(
            "POST /run HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nContent-Length: {length}\r\n\r\n{body}"
        ))
    }

    fn run(&self, tool: &str, input: &str) -> (u16, String) {
        let body = json!({"tool": tool, "input": input}).to_string();
        self.post(&format!("http://{}", self.host), &body)
    }
}

const VALID: &str = r#"{"resourceType":"Patient","active":true}"#;

#[test]
fn both_tools_give_an_outcome() {
    let page = page("outcomes");
    for input in [
        VALID,
        r#"{"resourceType":"Patient","contact":[{"gender":"female"}]}"#,
        r#"{"resourceType":"Patient","active":tru}"#,
        "",
    ] {
        let expected = outcome(&validate(input, &Answers::default()));
        assert_eq!(page.run("ironfly", input), (200, expected), "{input}");
    }
    assert_eq!(page.run("other", VALID), page.run("ironfly", VALID));

    let (status, why) = page.run("other", "{}");
    // `exit code: 1` on Windows, `exit status: 1` elsewhere.
    assert!(status == 422 && why.starts_with("exit ") && why.contains(": 1"));
    assert_eq!(page.run("none", VALID), (422, "no tool none".into()));
    let own = format!("http://{}", page.host);
    assert_eq!(
        page.post(&own, r#"{"tool":"ironfly"}"#),
        (422, "no input".into())
    );
    // They can hold data of real patients.
    let files = fs::read_dir(page.folder.join("target")).unwrap().count();
    assert_eq!(files, 0);
}

#[test]
fn only_its_own_page_is_answered() {
    let page = page("own");
    let get = |host: &str| page.send(&format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n"));
    let (status, html) = get(&page.host);
    assert_eq!(status, 200);
    assert!(html.contains(r#"<span id="tool">other</span>"#));
    assert!(!html.contains("src=") && !html.contains("url(") && !html.contains("<link"));
    assert_eq!(get("example.org").0, 403);

    let body = json!({"tool": "ironfly", "input": VALID}).to_string();
    assert_eq!(page.post("http://example.org", &body).0, 403);
}

/// Its example shows an issue of each kind.
#[test]
fn the_example_has_issues() {
    let html = include_str!("../src/bin/validate-page/page.html");
    let (_, rest) = html.split_once("<textarea").unwrap();
    let (_, rest) = rest.split_once(">\n").unwrap();
    let (example, _) = rest.split_once("</textarea>").unwrap();
    let issues = validate(example, &Answers::default());
    for (id, path) in [
        ("INVALID_CODE", "Observation.status"),
        ("INVALID_REFERENCE", "Observation.subject"),
        ("per-1", "Observation.effective[x]"),
        ("MISSING_ELEMENT", "Observation.component[0].code"),
        ("UNCHECKED_CODES", "Observation"),
    ] {
        assert!(issues.iter().any(|i| i.id == id && i.path == path), "{id}");
    }
}
