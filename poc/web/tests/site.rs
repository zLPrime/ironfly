//! Starts the website and talks to it as a browser would, or as another site would try to.
//! A made-up service stands for the other tools.

#![allow(clippy::indexing_slicing, clippy::string_slice, clippy::unwrap_used)]

use ironfly_validator::{Answers, outcome, validate};
use serde_json::json;
use std::{
    ffi::OsString,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, channel},
    thread,
    time::Duration,
};

const RULES: &str = r#"{"fhirPathRules":[{"path":"Patient.name","method":"redact"}]}"#;
const PATIENT: &str = r#"{"resourceType":"Patient","active":true,"name":[{"family":"A"}]}"#;
const INVALID: &str = r#"{"resourceType":"Patient","active":1}"#;
const VIEW: &str =
    r#"{"resource":"Patient","select":[{"column":[{"name":"active","path":"active"}]}]}"#;

struct Site {
    server: Child,
    /// Where it runs, and puts temporary files if it has any.
    folder: PathBuf,
    /// `127.0.0.1:50123`.
    host: String,
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

fn command(name: &str, settings: &[(&str, &str)]) -> (Command, PathBuf) {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_ironfly-web"));
    for name in ["SITE", "TOOLS", "SECONDS", "NO_PROXY", "no_proxy"] {
        command.env_remove(name);
    }
    command
        .env("LISTEN", "127.0.0.1:0")
        .envs(["TMP", "TEMP", "TMPDIR"].map(|name| (name, &folder)))
        .envs(settings.iter().copied())
        .current_dir(&folder)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    (command, folder)
}

fn site(name: &str, settings: &[(&str, &str)]) -> Site {
    let (mut command, folder) = command(name, settings);
    let mut server = command.spawn().unwrap();
    let mut line = String::new();
    let mut stdout = BufReader::new(server.stdout.take().unwrap());
    stdout.read_line(&mut line).unwrap();
    let host = line.trim().strip_prefix("http://").unwrap().into();
    // So that `leaves_nothing` sees the rest.
    server.stdout = Some(stdout.into_inner());
    Site {
        server,
        folder,
        host,
    }
}

/// The status, the headers and the body.
type Answer = (u16, String, String);

impl Site {
    fn open(&self, request: &[u8]) -> TcpStream {
        let mut stream = TcpStream::connect(&self.host).unwrap();
        stream.write_all(request).unwrap();
        stream
    }

    /// Every answer must have the headers that protect the input.
    fn send(&self, request: &str) -> Answer {
        let answer = read(self.open(request.as_bytes()));
        // It isn't HTTP, so that nothing of ours has seen it.
        if answer.0 != 400 {
            protected(&answer);
        }
        answer
    }

    fn get(&self, path: &str) -> Answer {
        let host = &self.host;
        self.send(&format!(
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        ))
    }

    /// The start of a request of its own page to `/api/{name}`.
    fn ours(&self, name: &str) -> String {
        format!(
            "POST /api/{name} HTTP/1.1\r\nHost: {0}\r\nOrigin: http://{0}\r\nConnection: close\r\n",
            self.host
        )
    }

    fn request(&self, name: &str, body: &str) -> String {
        let length = body.len();
        format!("{}Content-Length: {length}\r\n\r\n{body}", self.ours(name))
    }

    /// The status and the body.
    fn ask(&self, name: &str, body: &str) -> (u16, String) {
        let (status, head, answer) = self.send(&self.request(name, body));
        assert!(head.contains("content-type: text/plain; charset=utf-8\r\n"));
        (status, answer)
    }

    /// Whether it has written nothing to its folder or its output, which could hold data of real patients. It ends.
    fn leaves_nothing(mut self) -> bool {
        self.server.kill().unwrap();
        let mut output = String::new();
        let (stdout, stderr) = (self.server.stdout.take(), self.server.stderr.take());
        stdout.unwrap().read_to_string(&mut output).unwrap();
        stderr.unwrap().read_to_string(&mut output).unwrap();
        output.is_empty() && fs::read_dir(&self.folder).unwrap().count() == 0
    }
}

fn read(mut stream: TcpStream) -> Answer {
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    (
        head[9..12].parse().unwrap(),
        format!("{head}\r\n"),
        body.into(),
    )
}

fn protected((status, head, _): &Answer) {
    for header in [
        "content-security-policy: default-src 'self' 'unsafe-inline'\r\n",
        "cache-control: no-store\r\n",
        "x-content-type-options: nosniff\r\n",
    ] {
        assert!(head.contains(header), "{status}: {head}");
    }
}

fn job(rules: &str, input: &str) -> String {
    json!({"rules": rules, "input": input}).to_string()
}

fn table(view: &str, resources: &[&str]) -> String {
    json!({"view": view, "resources": resources}).to_string()
}

/// The text that a page starts with in the field of that name.
fn example<'a>(html: &'a str, id: &str) -> &'a str {
    let field = format!(r#"<textarea id="{id}""#);
    let (_, rest) = html.split_once(&field).unwrap();
    let (_, rest) = rest.split_once(">\n").unwrap();
    rest.split_once("</textarea>").unwrap().0
}

/// What the service got: `POST /echo?a=b`, then the body. Or that the website has left: ``.
type Requests = Receiver<(String, String)>;

/// Its address, such as `127.0.0.1:50124`. The path of a request says how it answers.
fn service() -> (String, Requests) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = listener.local_addr().unwrap().to_string();
    let (sender, requests) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let sender = sender.clone();
            thread::spawn(move || {
                let mut stream = BufReader::new(stream.unwrap());
                let mut lines = Vec::new();
                while lines.last().is_none_or(|line| line != "\r\n") {
                    let mut line = String::new();
                    assert!(stream.read_line(&mut line).unwrap() > 0);
                    lines.push(line.to_ascii_lowercase());
                }
                // ASP.NET takes no other type.
                assert!(lines.contains(&"content-type: application/json\r\n".into()));
                let length = lines
                    .iter()
                    .find_map(|line| line.strip_prefix("content-length: "));
                let mut body = vec![0; length.unwrap_or("0").trim().parse().unwrap()];
                stream.read_exact(&mut body).unwrap();
                let body = String::from_utf8(body).unwrap();
                let target = lines[0].strip_suffix(" http/1.1\r\n").unwrap().to_string();
                sender.send((target.clone(), body)).unwrap();
                let path = target.split(['/', '?']).nth(1).unwrap();
                let answer = match path {
                    "echo" => ("200 OK", "Content-Type: text/html\r\n", "<b>it says</b>"),
                    "wrong" => ("422 Unprocessable Content", "", "INVALID_TYPE <b>"),
                    "broken" => ("500 Internal Server Error", "", ""),
                    "moved" => ("302 Found", "Location: /echo\r\n", ""),
                    "drip" => {
                        // 6 s in all, if the website waits for it.
                        let head = b"HTTP/1.1 200 OK\r\nContent-Length: 30\r\n\r\n";
                        stream.get_mut().write_all(head).unwrap();
                        for _ in 0..30 {
                            let _ = stream.get_mut().write_all(b" ");
                            thread::sleep(Duration::from_millis(200));
                        }
                        return;
                    }
                    "kept" => {
                        // It closes the connection only when the next request comes on it.
                        let answer = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
                        stream.get_mut().write_all(answer).unwrap();
                        let _ = stream.read(&mut [0]);
                        return;
                    }
                    _ => {
                        // It is stuck, until the website closes the connection.
                        let _ = stream.read(&mut [0]);
                        let _ = sender.send(Default::default());
                        return;
                    }
                };
                let (status, headers, text) = answer;
                let length = text.len();
                write!(stream.get_mut(), "HTTP/1.1 {status}\r\n{headers}Content-Length: {length}\r\nConnection: close\r\n\r\n{text}").unwrap();
            });
        }
    });
    (host, requests)
}

fn next(requests: &Requests) -> (String, String) {
    requests.recv_timeout(Duration::from_secs(20)).unwrap()
}

#[test]
fn the_pages_load_nothing_from_elsewhere() {
    let site = site("pages", &[]);
    let (status, head, _) = site.get("/");
    assert!((300..400).contains(&status) && head.contains("location: /anonymizer\r\n"));
    for (name, tool) in [
        ("anonymizer", "microsoft"),
        ("validator", "hl7"),
        ("table-maker", "sof-js"),
    ] {
        let (status, head, html) = site.get(&format!("/{name}"));
        assert_eq!(status, 200);
        assert!(head.contains("content-type: text/html; charset=utf-8\r\n"));
        assert!(html.contains(&format!(r#"<span id="tool">{tool}</span>"#)));
        for other in ["anonymizer", "validator", "table-maker"] {
            let current = html.contains(&format!(r#"<a href="/{other}" aria-current="page">"#));
            assert_eq!(current, other == name);
            assert!(html.contains(&format!(r#"<a href="/{other}""#)));
        }
        assert!(!html.contains("real patient data") && !html.contains("{warning}"));
        // Only its own files.
        let mut rest = html;
        for own in [
            r#"<link rel="stylesheet" href="/site.css">"#,
            r#"<script src="/site.js"></script>"#,
        ] {
            assert!(rest.contains(own));
            rest = rest.replacen(own, "", 1);
        }
        assert!(!rest.contains("src=") && !rest.contains("url(") && !rest.contains("<link"));
    }
    for (path, kind) in [("/site.css", "css"), ("/site.js", "javascript")] {
        let (status, head, text) = site.get(path);
        assert_eq!(status, 200);
        assert!(head.contains(&format!("content-type: text/{kind}; charset=utf-8\r\n")));
        for loads in ["src=", "url(", "<link", "@import", "import(", "://"] {
            assert!(!text.contains(loads), "{path} {loads}");
        }
    }
}

#[test]
fn ironfly_runs() {
    let site = site("ironfly", &[]);
    let (status, answer) = site.ask("anonymize", &job(RULES, PATIENT));
    assert!(status == 200 && answer.contains("REDACTED") && !answer.contains("family"));
    for (body, expected) in [
        (job(RULES, INVALID), "INVALID_TYPE Patient.active"),
        (job("{}", PATIENT), "no fhirPathRules"),
        ("{}".into(), "no rules"),
        (r#"{"rules":"{}"}"#.into(), "no input"),
        (String::new(), "EOF"),
    ] {
        let (status, answer) = site.ask("anonymize", &body);
        assert!(status == 422 && answer.contains(expected), "{answer}");
    }
    for input in [
        r#"{"resourceType":"Patient","active":true}"#,
        r#"{"resourceType":"Patient","contact":[{"gender":"female"}]}"#,
        r#"{"resourceType":"Patient","active":tru}"#,
        "",
    ] {
        let expected = outcome(&validate(input, &Answers::default()));
        assert_eq!(site.ask("validate", input), (200, expected), "{input}");
    }
    let observation = r#"{"resourceType":"Observation","status":"final","code":{"text":"x"},"valueQuantity":{"value":75.50}}"#;
    let value = r#"{"resource":"Observation","select":[{"column":[{"name":"b","path":"value.value"},{"name":"a","path":"id"}]}]}"#;
    for (view, resources, expected) in [
        // The columns in the order of the view, and numbers as written.
        (
            value,
            &[observation, PATIENT, observation][..],
            r#"{"columns":["b","a"],"rows":[{"b":75.50,"a":null},{"b":75.50,"a":null}]}"#,
        ),
        // The columns also without a row.
        (VIEW, &[observation], r#"{"columns":["active"],"rows":[]}"#),
        (VIEW, &[], r#"{"columns":["active"],"rows":[]}"#),
    ] {
        let answer = site.ask("tabulate", &table(view, resources));
        assert_eq!(answer, (200, expected.into()));
    }
    for (body, expected) in [
        (table("{}", &[PATIENT]), "view: "),
        (table(VIEW, &[INVALID]), "INVALID_TYPE Patient.active: "),
        (table(VIEW, &[""]), "MALFORMED_JSON: "),
        (
            table(VIEW, &[PATIENT, INVALID]),
            "resource 2: INVALID_TYPE Patient.active: ",
        ),
        ("{}".into(), "no view"),
        (json!({"view": VIEW}).to_string(), "no resources"),
        (
            json!({"view": VIEW, "resources": PATIENT}).to_string(),
            "no resources",
        ),
        (
            json!({"view": VIEW, "resources": [PATIENT, 1]}).to_string(),
            "resource 2: not a text",
        ),
    ] {
        let (status, answer) = site.ask("tabulate", &body);
        assert!(status == 422 && answer.starts_with(expected), "{answer}");
    }
    // Every resource with an error.
    let (_, answer) = site.ask("tabulate", &table(VIEW, &[INVALID, PATIENT, INVALID]));
    let places: Vec<_> = answer.lines().map(|line| &line[..11]).collect();
    assert_eq!(places, ["resource 1:", "resource 3:"]);
    assert!(site.leaves_nothing());
}

#[test]
fn a_tool_runs_beside_ironfly() {
    let (host, requests) = service();
    let tools =
        format!("other=http://{host}/echo?a=b&c=http://example.org wrong=http://{host}/wrong");
    let site = site("tools", &[("TOOLS", &tools)]);
    // Unchanged, even if it isn't JSON.
    for body in [&job(RULES, PATIENT), PATIENT, "\u{feff}{ \"a\": 75.50", ""] {
        // As text, whatever the tool calls it.
        assert_eq!(
            site.ask("other", body),
            (200, "<b>it says</b>".into()),
            "{body}"
        );
        let target = "post /echo?a=b&c=http://example.org".into();
        assert_eq!(next(&requests), (target, body.to_string()));
    }
    let wrong = site.ask("wrong", INVALID);
    assert_eq!(wrong, (422, "INVALID_TYPE <b>".into()));
    next(&requests);
    // Only a name in the settings, never an address.
    for (name, expected) in [
        ("second", "no tool second"),
        ("hl7", "no tool hl7"),
        (
            &format!("http:%2F%2F{host}%2Fecho"),
            &format!("no tool http://{host}/echo"),
        ),
    ] {
        assert_eq!(site.ask(name, PATIENT), (422, expected.into()));
    }
    assert!(requests.try_recv().is_err());
    assert!(site.leaves_nothing());
}

#[test]
fn a_tool_that_fails_says_why() {
    let (host, requests) = service();
    // Nobody listens there any more.
    let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
    let tools = format!(
        "broken=http://{host}/broken moved=http://{host}/moved gone=http://{}/",
        gone.unwrap()
    );
    let site = site("fails", &[("TOOLS", &tools)]);
    for (name, expected) in [
        ("broken", "broken answered 500 Internal Server Error"),
        ("moved", "moved answered 302 Found"),
        ("gone", "gone isn't running, or still starting"),
    ] {
        assert_eq!(site.ask(name, PATIENT), (422, expected.into()));
        assert_eq!(site.ask("anonymize", &job(RULES, PATIENT)).0, 200);
    }
    // It didn't follow to `/echo`.
    assert_eq!(requests.try_iter().count(), 2);
    assert!(site.leaves_nothing());
}

/// Such as HL7's, which closes a connection that wasn't used for a while.
#[test]
fn a_connection_is_not_used_again() {
    let (host, _requests) = service();
    let site = site("kept", &[("TOOLS", &format!("kept=http://{host}/kept"))]);
    for _ in 0..2 {
        assert_eq!(site.ask("kept", PATIENT), (200, "ok".into()));
    }
}

/// It would get the input.
#[test]
fn no_proxy_is_used() {
    let (host, requests) = service();
    let (proxy, proxied) = service();
    let proxy = format!("http://{proxy}");
    let settings = ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"];
    let mut settings = settings.map(|name| (name, proxy.as_str())).to_vec();
    let tools = format!("other=http://{host}/echo");
    settings.push(("TOOLS", &tools));
    let site = site("proxy", &settings);
    assert_eq!(site.ask("other", PATIENT).0, 200);
    assert_eq!(next(&requests).1, PATIENT);
    assert!(proxied.try_recv().is_err());
}

#[test]
fn a_large_input_is_accepted() {
    let (host, requests) = service();
    let tools = format!("other=http://{host}/echo");
    let site = site("large", &[("TOOLS", &tools)]);
    let input = |bytes| PATIENT.to_string() + &" ".repeat(bytes - PATIENT.len());
    let expected = outcome(&validate(PATIENT, &Answers::default()));
    assert_eq!(site.ask("validate", &input(3_000_000)), (200, expected));
    let body = job(RULES, &input(3_000_000));
    assert_eq!(site.ask("anonymize", &body).0, 200);
    let body = table(VIEW, &[&input(3_000_000)]);
    assert_eq!(site.ask("tabulate", &body).0, 200);
    assert_eq!(site.ask("other", &input(50_000_000)).0, 200);
    assert_eq!(next(&requests).1.len(), 50_000_000);
}

#[test]
fn a_stuck_tool_is_given_up() {
    let (host, requests) = service();
    let tools = format!("stuck=http://{host}/stuck drip=http://{host}/drip");
    let site = site("stuck", &[("TOOLS", &tools), ("SECONDS", "1")]);
    let expected = "took too long, so it was given up after 1 s";
    assert_eq!(site.ask("stuck", PATIENT), (422, expected.into()));
    assert_eq!(next(&requests).1, PATIENT);
    assert_eq!(next(&requests), Default::default());
    // Also if a part of its answer comes all the time.
    assert_eq!(site.ask("drip", PATIENT), (422, expected.into()));
    assert!(site.leaves_nothing());
}

#[test]
fn a_stuck_tool_holds_up_nobody() {
    let (host, requests) = service();
    let tools = format!("stuck=http://{host}/stuck");
    let site = site("waits", &[("TOOLS", &tools), ("SECONDS", "3600")]);
    let waiting = site.open(site.request("stuck", PATIENT).as_bytes());
    assert_eq!(next(&requests).1, PATIENT);
    assert_eq!(site.ask("anonymize", &job(RULES, PATIENT)).0, 200);
    assert_eq!(site.ask("validate", PATIENT).0, 200);
    assert_eq!(site.get("/validator").0, 200);
    // A browser that has gone away needs no answer.
    assert!(requests.try_recv().is_err());
    drop(waiting);
    assert_eq!(next(&requests), Default::default());
}

/// Another site could otherwise read patient data, or use the tools: by its own address made to point here, or by a form.
#[test]
fn other_sites_are_refused() {
    let (service, requests) = service();
    let tools = format!("other=http://{service}/echo");
    let site = site("refused", &[("TOOLS", &tools)]);
    let host = &site.host;
    let port = host.split_once(':').unwrap().1;
    for (headers, status) in [
        (format!("Host: {host}\r\n"), 200),
        (format!("Host: localhost:{port}\r\n"), 200),
        (format!("Host: example.org:{port}\r\n"), 403),
        ("Host: example.org\r\n".into(), 403),
        ("Host: 127.0.0.1\r\n".into(), 403),
        (String::new(), 403),
        (format!("Host: {host}\r\nHost: example.org\r\n"), 403),
        (
            format!("Host: {host}\r\nOrigin: http://example.org\r\n"),
            403,
        ),
    ] {
        for path in [
            "/anonymizer",
            "/validator",
            "/table-maker",
            "/site.css",
            "/site.js",
        ] {
            let request = format!("GET {path} HTTP/1.1\r\n{headers}Connection: close\r\n\r\n");
            assert_eq!(site.send(&request).0, status, "{path} {headers}");
        }
    }
    // Each takes only what it needs of it.
    let body = json!({"rules": RULES, "input": PATIENT, "view": VIEW, "resources": [PATIENT]});
    let body = body.to_string();
    let length = body.len();
    for (origin, status) in [
        (format!("Origin: http://{host}\r\n"), 200),
        (String::new(), 403),
        ("Origin: null\r\n".into(), 403),
        ("Origin: http://example.org\r\n".into(), 403),
        ("Origin: http://127.0.0.1\r\n".into(), 403),
        (format!("Origin: https://{host}\r\n"), 403),
        (format!("Origin: http://localhost:{port}\r\n"), 403),
        (
            format!("Origin: http://{host}\r\nOrigin: http://example.org\r\n"),
            403,
        ),
    ] {
        for name in ["anonymize", "validate", "tabulate", "other"] {
            let request = format!(
                "POST /api/{name} HTTP/1.1\r\nHost: {host}\r\n{origin}Connection: close\r\nContent-Length: {length}\r\n\r\n{body}"
            );
            assert_eq!(site.send(&request).0, status, "{name} {origin}");
        }
    }
    for method in ["HEAD", "PUT", "OPTIONS", "DELETE"] {
        for path in ["/anonymizer", "/api/other"] {
            let request =
                format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
            assert_eq!(site.send(&request).0, 403, "{method} {path}");
        }
    }
    assert_eq!(requests.try_iter().count(), 1);
}

/// Then other names are refused, also those of this computer.
#[test]
fn a_hosted_site_has_its_own_name_and_a_warning() {
    let site = site("hosted", &[("SITE", "https://ironfly.example.org")]);
    let local = site.host.clone();
    for (host, status) in [
        ("ironfly.example.org", 200),
        ("ironfly.example.org:443", 403),
        ("example.org", 403),
        (&local, 403),
    ] {
        for path in ["/anonymizer", "/validator", "/table-maker"] {
            let (got, _, html) = site.send(&format!(
                "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
            ));
            assert_eq!(got, status, "{host}");
            let warning = "Don't enter real patient data: it is sent to this server";
            assert_eq!(html.contains(warning), status == 200);
        }
    }
    let length = PATIENT.len();
    for (origin, status) in [
        ("https://ironfly.example.org", 200),
        ("http://ironfly.example.org", 403),
        ("https://example.org", 403),
        (&format!("http://{local}"), 403),
    ] {
        let request = format!(
            "POST /api/validate HTTP/1.1\r\nHost: ironfly.example.org\r\nOrigin: {origin}\r\nConnection: close\r\nContent-Length: {length}\r\n\r\n{PATIENT}"
        );
        assert_eq!(site.send(&request).0, status, "{origin}");
    }
}

#[test]
fn wrong_requests_are_refused() {
    let site = site("wrong", &[]);
    let ours = site.ours("anonymize");
    let put = ours.replace("POST /api/anonymize", "PUT /anonymizer");
    let other = ours.replace("POST /api/anonymize", "GET /other");
    for (request, status) in [
        ("nonsense\r\n\r\n".into(), 400),
        (format!("{other}\r\n"), 404),
        (format!("{put}\r\n"), 405),
        (format!("{ours}\r\n"), 422),
        (format!("{ours}Content-Length: x\r\n\r\n"), 400),
        // Without waiting for all of it.
        (format!("{ours}Content-Length: 99999999999\r\n\r\n"), 413),
        (format!("{ours}Content-Length: 50000001\r\n\r\n"), 413),
    ] {
        assert_eq!(site.send(&request).0, status, "{request}");
    }
    // Without a length, it is counted: 50 MB in a chunk of its own, then one byte. It never ends.
    let chunks = format!(
        "{ours}Transfer-Encoding: chunked\r\n\r\n2faf080\r\n{}\r\n1\r\n \r\n",
        " ".repeat(50_000_000)
    );
    assert_eq!(site.send(&chunks).0, 413);

    let mut binary = format!("{}Content-Length: 1\r\n\r\n", site.ours("validate")).into_bytes();
    binary.push(0xff);
    let answer = read(site.open(&binary));
    assert_eq!(answer.0, 400);
    protected(&answer);
    assert!(site.leaves_nothing());
}

#[test]
fn wrong_settings_are_refused() {
    for (name, value) in [
        ("LISTEN", "nowhere"),
        ("SITE", "ironfly.example.org"),
        ("SITE", "https://ironfly.example.org/"),
        ("SITE", "https://ironfly.example.org:443"),
        ("SITE", "ftp://ironfly.example.org"),
        ("SITE", ""),
        ("TOOLS", "hl7"),
        ("TOOLS", "hl7=127.0.0.1"),
        ("TOOLS", "hl7=https://127.0.0.1"),
        ("SECONDS", "soon"),
    ] {
        let output = command("settings", &[(name, value)]).0.output().unwrap();
        let why = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(2), "{name}={value}");
        assert!(why.starts_with(&format!("{name}={value}: ")), "{why}");
        assert!(output.stdout.is_empty());
    }
    #[cfg(windows)]
    let wrong: OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0xD800]);
    #[cfg(unix)]
    let wrong: OsString = std::os::unix::ffi::OsStringExt::from_vec(vec![0xFF]);
    for name in ["LISTEN", "SITE", "TOOLS", "SECONDS"] {
        let mut command = command("settings", &[]).0;
        let output = command.env(name, &wrong).output().unwrap();
        let why = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(2), "{name}");
        assert!(why.starts_with(&format!("{name}: ")), "{why}");
    }
}

#[test]
fn only_this_computer_reaches_it_by_default() {
    let mut command = command("default", &[]).0;
    let mut server = command.env_remove("LISTEN").spawn().unwrap();
    let mut line = String::new();
    let mut stdout = BufReader::new(server.stdout.take().unwrap());
    stdout.read_line(&mut line).unwrap();
    let _ = server.kill();
    server.wait().unwrap();
    if line.is_empty() {
        // Another program has the port.
        let mut why = String::new();
        server.stderr.unwrap().read_to_string(&mut why).unwrap();
        assert!(why.starts_with("LISTEN=127.0.0.1:8080: "), "{why}");
    } else {
        assert_eq!(line, "http://127.0.0.1:8080\n");
    }
}

/// The validator's example shows an issue of each kind.
#[test]
fn the_example_has_issues() {
    let example = example(include_str!("../src/validator.html"), "input");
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

/// The table maker's example has a reference by `fullUrl`. `sof-js` doesn't find it, so the tables differ in one cell.
#[test]
fn the_example_has_rows() {
    let site = site("example", &[]);
    let html = include_str!("../src/table-maker.html");
    let body = table(example(html, "view"), &[example(html, "resources")]);
    let expected = concat!(
        r#"{"columns":["id","patient","part","value"],"rows":["#,
        r#"{"id":"morning","patient":"23","part":"Systolic","value":120.50},"#,
        r#"{"id":"morning","patient":"23","part":"Diastolic","value":80},"#,
        r#"{"id":"evening","patient":"23","part":"Systolic","value":117.25}]}"#
    );
    assert_eq!(site.ask("tabulate", &body), (200, expected.into()));
}
