//! A page to try rules on: `cargo run --release --bin page`, then open <http://127.0.0.1:8080>.
//!
//! It shows what Ironfly makes of a resource, beside what a tool of `anonymizer/tools.txt` does.
//! Another port and tools file can follow: `-- 8081 my-tools.txt`. It is only for this computer.

mod compare;
mod http;
#[path = "../../../../src/json.rs"]
mod json; // Ironfly's own: it keeps the order of properties and the text of numbers.
mod tools;

use compare::{Line, compare};
use ironfly::{Category, Error};
use ironfly_anonymizer::Rules;
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    net::{TcpListener, TcpStream},
    process::ExitCode,
    sync::Arc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tools::Tools;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let port = args.next().unwrap_or("8080".into());
    let file = args.next().unwrap_or("anonymizer/tools.txt".into());
    match serve(&port, &file) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn serve(port: &str, file: &str) -> Result<(), String> {
    let number = port.parse().map_err(|_| format!("{port} isn't a port"))?;
    let failed = |e: io::Error| format!("port {port}: {e}");
    let listener = TcpListener::bind(("127.0.0.1", number)).map_err(failed)?;
    let port = listener.local_addr().map_err(failed)?.port();
    let tools = Arc::new(Tools::new(file, port).map_err(|e| format!("{file}: {e}"))?);
    println!("http://127.0.0.1:{port}");
    io::stdout().flush().map_err(failed)?;
    for stream in listener.incoming().flatten() {
        let tools = Arc::clone(&tools);
        // So that a slow tool doesn't hold up Ironfly's result.
        thread::spawn(move || respond(&stream, port, &tools));
    }
    Ok(())
}

/// A browser that has gone away needs no answer, so nothing here fails.
fn respond(stream: &TcpStream, port: u16, tools: &Tools) {
    let Some(request) = http::read(stream) else {
        let _ = http::answer(
            stream,
            "400 Bad Request",
            "text/plain",
            "not a valid request",
        );
        return;
    };
    let _ = match request.target.as_str() {
        _ if !request.is_ours(port) => http::answer(
            stream,
            "403 Forbidden",
            "text/plain",
            "only for its own page",
        ),
        "GET /" => http::answer(stream, "200 OK", "text/html", include_str!("page.html")),
        "GET /page.js" => {
            http::answer(stream, "200 OK", "text/javascript", include_str!("page.js"))
        }
        "GET /page.css" => http::answer(stream, "200 OK", "text/css", include_str!("page.css")),
        "GET /tools" => {
            let names = json!(tools.names()).to_string();
            http::answer(stream, "200 OK", "application/json", &names)
        }
        "POST /run" => match run(&request.body, tools) {
            Some(answer) => http::answer(stream, "200 OK", "application/json", &answer.to_string()),
            None => http::answer(stream, "400 Bad Request", "text/plain", "not a run"),
        },
        _ => http::answer(stream, "404 Not Found", "text/plain", "no such page"),
    };
}

/// `{"tool":"microsoft","rules":"…","input":"…"}`, or an empty `tool` for only Ironfly.
fn run(body: &str, tools: &Tools) -> Option<Value> {
    let body: Value = serde_json::from_str(body).ok()?;
    let text = |name: &str| body.get(name)?.as_str();
    let (tool, rules, input) = (text("tool")?, text("rules")?, text("input")?);

    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let today = now.unwrap_or_default().as_secs() / 86_400;
    let start = Instant::now();
    let ours = Rules::new(rules).and_then(|rules| rules.anonymize(input, today as i64));
    let our_time = start.elapsed();
    if tool.is_empty() {
        let lines = ours.and_then(|o| compare(&o, &o).map_err(|e| vec![e]));
        return Some(json!({"ironfly": shown(lines.map(|c| c.ours), our_time)}));
    }

    let (theirs, their_time) = tools.run(tool, rules, input);
    let alone = |json: &str| compare(json, json).map(|c| c.ours);
    let (ours, theirs, differences) = match (ours, theirs) {
        (Ok(ours), Ok(theirs)) => match compare(&ours, &theirs) {
            Ok(both) => (Ok(both.ours), Ok(both.theirs), both.differences),
            Err(why) => (alone(&ours).map_err(|e| vec![e]), Err(why), 1),
        },
        (Ok(ours), Err(why)) => (alone(&ours).map_err(|e| vec![e]), Err(why), 1),
        (Err(why), Ok(theirs)) => (Err(why), alone(&theirs), 1),
        (Err(ours), Err(theirs)) => (Err(ours), Err(theirs), 0),
    };
    Some(json!({
        "ironfly": shown(ours, our_time),
        "tool": shown(theirs.map_err(|e| vec![e]), their_time),
        "differences": differences,
    }))
}

fn shown(result: Result<Vec<Line>, Vec<String>>, time: Duration) -> Value {
    let milliseconds = time.as_secs_f64() * 1000.0;
    match result {
        Ok(lines) => {
            let line = |l: Line| json!({"text": l.text, "differs": l.differs});
            let lines: Vec<_> = lines.into_iter().map(line).collect();
            json!({"milliseconds": milliseconds, "lines": lines})
        }
        Err(errors) => json!({"milliseconds": milliseconds, "errors": errors}),
    }
}
