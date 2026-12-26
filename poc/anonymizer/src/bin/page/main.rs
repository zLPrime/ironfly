//! A page to try rules on: `cargo run --release --bin page`, then open <http://127.0.0.1:8080>.
//!
//! It shows what Ironfly makes of a resource, beside what the first tool of `poc/anonymizer/tools.txt` does.
//! Another port, tools file and time limit in seconds can follow: `-- 8081 my-tools.txt 60`. It is only for this computer.

mod http;
mod tools;

use ironfly_anonymizer::Rules;
use serde_json::Value;
use std::{
    ffi::OsString,
    io,
    net::{TcpListener, TcpStream},
    process::exit,
    sync::Arc,
    thread,
    time::UNIX_EPOCH,
};
use tools::Tool;

fn main() -> io::Result<()> {
    let args = std::env::args_os().skip(1).map(OsString::into_string);
    let Ok(args) = args.collect::<Result<Vec<_>, _>>() else {
        eprintln!("usage: page [port] [tools file] [seconds]");
        exit(2)
    };
    let mut args = args.into_iter();
    let port = args.next().unwrap_or("8080".into());
    let file = args.next().unwrap_or("poc/anonymizer/tools.txt".into());
    let seconds = args.next().unwrap_or("30".into());
    let seconds = seconds.parse().map_err(io::Error::other)?;
    let listener = TcpListener::bind(format!("127.0.0.1:{port}"))?;
    let port = listener.local_addr()?.port();
    let tool = Arc::new(Tool::new(&file, port, seconds)?);
    println!("http://127.0.0.1:{port}");
    for stream in listener.incoming().flatten() {
        let tool = Arc::clone(&tool);
        // So that a slow tool doesn't hold up Ironfly's result. A browser that has gone away needs no answer.
        thread::spawn(move || respond(&stream, port, &tool));
    }
    Ok(())
}

fn respond(stream: &TcpStream, port: u16, tool: &Tool) -> io::Result<()> {
    let Some(request) = http::read(stream) else {
        return http::answer(stream, "400 Bad Request", "not a valid request");
    };
    if !request.is_ours(port) {
        return http::answer(stream, "403 Forbidden", "only for its own page");
    }
    match request.target.as_str() {
        "GET /" => {
            let page = include_str!("page.html").replace("{tool}", &tool.name);
            http::answer(stream, "200 OK", &page)
        }
        "POST /run" => match run(&request.body, tool) {
            Ok(json) => http::answer(stream, "200 OK", &json),
            Err(why) => http::answer(stream, "422 Unprocessable Content", &why),
        },
        _ => http::answer(stream, "404 Not Found", "no such page"),
    }
}

/// What a tool makes of `{"tool":"microsoft","rules":"…","input":"…"}`, or what is wrong.
fn run(body: &str, other: &Tool) -> Result<String, String> {
    let body: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let text = |name: &str| {
        body.get(name)
            .and_then(Value::as_str)
            .ok_or(format!("no {name}"))
    };
    let (tool, rules, input) = (text("tool")?, text("rules")?, text("input")?);
    if tool == "ironfly" {
        let today = UNIX_EPOCH.elapsed().unwrap_or_default().as_secs() / 86_400;
        return Rules::new(rules)?.anonymize(input, today as i64);
    }
    if tool != other.name {
        return Err(format!("no tool {tool}"));
    }
    other.run(rules, input)
}
