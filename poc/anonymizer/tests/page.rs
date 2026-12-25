//! Starts the page's server and talks to it as a browser would, or as another site would try to.

#![allow(clippy::indexing_slicing, clippy::string_slice, clippy::unwrap_used)]

use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::{Child, Command, Stdio},
};

const RULES: &str = r#"{"fhirPathRules":[{"path":"Patient.name","method":"redact"}]}"#;
const PATIENT: &str =
    r#"{"resourceType":"Patient","multipleBirthInteger":2,"name":[{"family":"A"}]}"#;

struct Page {
    server: Child,
    /// `127.0.0.1:50123`.
    host: String,
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

/// Its tools are the command line itself, once with rules of its own, and two that don't work.
fn page(name: &str) -> Page {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("keep.json"),
        r#"{"fhirPathRules":[{"path":"Patient","method":"keep"}]}"#,
    )
    .unwrap();
    // A command can't have spaces, but the path to this repository could.
    let program = folder.join("anonymize.exe");
    fs::copy(env!("CARGO_BIN_EXE_anonymize"), program).unwrap();
    let tools = "# tool | command\n\
        same    | ./anonymize.exe -i {input} -o {output} -c {rules}\n\
        keeps   | ./anonymize.exe -i {input} -o {output} -c keep.json\n\
        silent  | ./anonymize.exe\n\
        missing | ./no-such-program {input}\n";
    fs::write(folder.join("tools.txt"), tools).unwrap();
    let mut server = Command::new(env!("CARGO_BIN_EXE_page"))
        .args(["0", "tools.txt"])
        .current_dir(folder)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    let stdout = server.stdout.take().unwrap();
    BufReader::new(stdout).read_line(&mut line).unwrap();
    let host = line.trim().strip_prefix("http://").unwrap().into();
    Page { server, host }
}

impl Page {
    /// The status, and all of the answer.
    fn send(&self, request: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(&self.host).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        match stream.read_to_string(&mut answer) {
            Ok(_) => (answer[9..12].parse().unwrap(), answer),
            // Windows drops the answer to a request that wasn't read to its end.
            Err(_) => (0, answer),
        }
    }

    fn get(&self, path: &str) -> (u16, String) {
        self.send(&format!(
            "GET {path} HTTP/1.1\r\nHost: {}\r\n\r\n",
            self.host
        ))
    }

    fn run(&self, tool: &str, rules: &str, input: &str) -> Value {
        let body = json!({"tool": tool, "rules": rules, "input": input}).to_string();
        let (status, answer) = self.send(&format!(
            "POST /run HTTP/1.1\r\nHost: {0}\r\nOrigin: http://{0}\r\nContent-Length: {1}\r\n\r\n{body}",
            self.host,
            body.len()
        ));
        assert_eq!(status, 200, "{answer}");
        serde_json::from_str(answer.split_once("\r\n\r\n").unwrap().1).unwrap()
    }
}

/// The lines, with `!` before each that differs.
fn lines(result: &Value) -> Vec<String> {
    let line = |line: &Value| {
        let mark = if line["differs"].as_bool().unwrap() {
            "!"
        } else {
            ""
        };
        format!("{mark}{}", line["text"].as_str().unwrap())
    };
    result["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(line)
        .collect()
}

#[test]
fn the_page_loads_nothing_from_elsewhere() {
    let page = page("loads");
    for (path, kind) in [
        ("/", "text/html"),
        ("/page.js", "text/javascript"),
        ("/page.css", "text/css"),
    ] {
        let (status, answer) = page.get(path);
        assert_eq!(status, 200, "{path}");
        assert!(
            answer.contains(&format!("Content-Type: {kind}; charset=utf-8\r\n")),
            "{answer}"
        );
        assert!(
            answer.contains("Content-Security-Policy: default-src 'none'; "),
            "{answer}"
        );
        assert!(answer.contains("Cache-Control: no-store\r\n"), "{answer}");
        let (_, body) = answer.split_once("\r\n\r\n").unwrap();
        // The example has some as identifiers, but no page loads them.
        assert!(
            !body.contains("src=\"http") && !body.contains("url("),
            "{path}"
        );
    }
    let (_, tools) = page.get("/tools");
    assert!(
        tools.ends_with(r#"["same","keeps","silent","missing"]"#),
        "{tools}"
    );
    assert_eq!(page.get("/other").0, 404);
}

/// Another site could otherwise read patient data, or start tools: by its own address made to point here, or by a form.
#[test]
fn other_sites_are_refused() {
    let page = page("refused");
    let host = &page.host;
    let port = host.split_once(':').unwrap().1;
    let get = |headers: &str| {
        page.send(&format!("GET /tools HTTP/1.1\r\n{headers}\r\n"))
            .0
    };
    assert_eq!(get(&format!("Host: {host}\r\n")), 200);
    assert_eq!(get(&format!("Host: localhost:{port}\r\n")), 200);
    assert_eq!(get(&format!("Host: example.org:{port}\r\n")), 403);
    assert_eq!(get("Host: 127.0.0.1\r\n"), 403);
    assert_eq!(get(""), 403);
    assert_eq!(get(&format!("Host: {host}\r\nHost: example.org\r\n")), 403);
    assert_eq!(
        get(&format!("Host: {host}\r\nOrigin: http://example.org\r\n")),
        403
    );

    let body = json!({"tool": "", "rules": RULES, "input": PATIENT}).to_string();
    let post = |origin: &str| {
        let length = body.len();
        page.send(&format!(
            "POST /run HTTP/1.1\r\nHost: {host}\r\n{origin}Content-Length: {length}\r\n\r\n{body}"
        ))
        .0
    };
    assert_eq!(post(&format!("Origin: http://{host}\r\n")), 200);
    // Browsers always send one with a POST.
    for origin in [
        "",
        "Origin: null\r\n",
        "Origin: http://example.org\r\n",
        "Origin: http://127.0.0.1\r\n",
    ] {
        assert_eq!(post(origin), 403, "{origin}");
    }
}

#[test]
fn wrong_requests_are_refused() {
    let page = page("wrong");
    let host = &page.host;
    let origin = format!("Host: {host}\r\nOrigin: http://{host}\r\n");
    for (request, status) in [
        ("nonsense\r\n\r\n".to_string(), 400),
        (format!("PUT / HTTP/1.1\r\n{origin}\r\n"), 404),
        (format!("POST /run HTTP/1.1\r\n{origin}\r\n"), 400),
        (
            format!("POST /run HTTP/1.1\r\n{origin}Content-Length: x\r\n\r\n"),
            400,
        ),
        (
            format!("POST /run HTTP/1.1\r\n{origin}Content-Length: 99999999999\r\n\r\n"),
            400,
        ),
        (
            format!("POST /run HTTP/1.1\r\n{origin}Content-Length: 2\r\n\r\n{{}}"),
            400,
        ),
    ] {
        assert_eq!(page.send(&request).0, status, "{request}");
    }
    let long = format!("GET / HTTP/1.1\r\n{}{origin}\r\n", "A: b\r\n".repeat(3_000));
    assert!([0, 400].contains(&page.send(&long).0));
}

#[test]
fn shows_what_ironfly_makes_of_it() {
    let page = page("ironfly");
    let answer = page.run("", RULES, PATIENT);
    let lines = lines(&answer["ironfly"]);
    assert_eq!(
        lines[..3],
        [
            "{",
            r#"  "resourceType": "Patient","#,
            r#"  "multipleBirthInteger": 2,"#
        ]
    );
    assert_eq!(lines.last().unwrap(), "}");
    assert!(answer["tool"].is_null() && answer["differences"].is_null());

    let answer = page.run("", RULES, r#"{"resourceType":"Patient","active":1}"#);
    assert_eq!(
        answer["ironfly"]["errors"],
        json!(["INVALID_TYPE Patient.active: not a boolean"])
    );
    let answer = page.run("", &RULES.replace("redact", "encrypt"), PATIENT);
    assert_eq!(
        answer["ironfly"]["errors"],
        json!([r#"{"method":"encrypt","path":"Patient.name"}: method isn't supported"#])
    );
}

#[test]
fn compares_with_a_tool() {
    let page = page("compares");
    let answer = page.run("same", RULES, PATIENT);
    assert_eq!(answer["differences"], 0);
    assert_eq!(answer["tool"]["lines"], answer["ironfly"]["lines"]);

    // It keeps the name, and adds no label.
    let answer = page.run("keeps", RULES, PATIENT);
    assert_eq!(answer["differences"], 2);
    let ours = lines(&answer["ironfly"]);
    assert!(
        ours.contains(&r#"!  "meta": {"#.into())
            && ours.contains(&r#"  "multipleBirthInteger": 2,"#.into()),
        "{ours:?}"
    );
    let theirs = lines(&answer["tool"]);
    assert!(
        theirs.contains(&r#"!      "family": "A""#.into()),
        "{theirs:?}"
    );

    // Both refuse it, or only one does.
    let wrong = r#"{"resourceType":"Patient","active":1}"#;
    assert_eq!(page.run("same", RULES, wrong)["differences"], 0);
    let wrong_rules = RULES.replace("redact", "encrypt");
    assert_eq!(page.run("keeps", &wrong_rules, PATIENT)["differences"], 1);
}

#[test]
fn a_tool_that_does_not_work_says_so() {
    let page = page("broken");
    let error = |tool: &str| {
        let answer = page.run(tool, RULES, PATIENT);
        answer["tool"]["errors"][0].as_str().unwrap().to_string()
    };
    assert!(
        error("silent").starts_with("usage: anonymize"),
        "{}",
        error("silent")
    );
    assert!(
        error("missing").starts_with("./no-such-program: "),
        "{}",
        error("missing")
    );
    // Only a name from the file, never a command.
    let own = format!("{} -i {{input}}", env!("CARGO_BIN_EXE_anonymize"));
    for tool in [own.as_str(), "microsoft"] {
        assert_eq!(error(tool), format!("no tool {tool}"));
    }
}

/// They can be of real patients.
#[test]
fn no_file_of_a_run_stays() {
    let page = page("stays");
    let port = page.host.split_once(':').unwrap().1;
    let folder = std::env::temp_dir().join(format!("ironfly-page-{port}"));
    assert!(folder.is_dir());
    for tool in ["same", "silent", "missing"] {
        page.run(tool, RULES, PATIENT);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0, "{tool}");
    }
}
