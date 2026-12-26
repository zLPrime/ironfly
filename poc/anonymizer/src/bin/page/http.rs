//! As much of HTTP as the page needs. Each connection carries one request.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::TcpStream,
};

pub struct Request {
    /// Such as `POST /run`.
    pub target: String,
    /// Names in lower case.
    headers: Vec<(String, String)>,
    pub body: String,
}

/// More than anybody pastes into a page.
const MAX_BYTES: u64 = 50_000_000;

/// `None` for anything but a complete, valid request.
pub fn read(stream: &TcpStream) -> Option<Request> {
    let mut lines = BufReader::new(stream.take(MAX_BYTES));
    let mut next = || {
        let mut line = String::new();
        lines.read_line(&mut line).ok()?;
        Some(line.strip_suffix("\r\n")?.to_string())
    };
    let target = next()?.split_once(" HTTP/1.")?.0.into();
    let mut headers = Vec::new();
    loop {
        let line = next()?;
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':')?;
        headers.push((name.to_ascii_lowercase(), value.trim().into()));
    }
    let mut request = Request {
        target,
        headers,
        body: String::new(),
    };
    let length = request
        .header("content-length")
        .unwrap_or("0")
        .parse()
        .ok()
        .filter(|length| *length <= MAX_BYTES)?;
    lines.take(length).read_to_string(&mut request.body).ok()?;
    (request.body.len() as u64 == length).then_some(request)
}

impl Request {
    /// `None` if it is missing, or there several times.
    fn header(&self, name: &str) -> Option<&str> {
        let mut values = self.headers.iter().filter(|(n, _)| n == name);
        let value = values.next().map(|(_, value)| value.as_str());
        value.filter(|_| values.next().is_none())
    }

    /// Whether it comes from our own page. Another site can make its own name point to this computer,
    /// but the browser still sends that name as `Host`. With each POST, it sends the site that asks as `Origin`.
    pub fn is_ours(&self, port: u16) -> bool {
        let names = ["127.0.0.1", "localhost"].map(|name| format!("{name}:{port}"));
        let Some(host) = self.header("host").filter(|h| names.iter().any(|n| n == h)) else {
            return false;
        };
        match self.header("origin") {
            Some(origin) => origin == format!("http://{host}"),
            None => self.target.starts_with("GET "),
        }
    }
}

/// `status` is such as `200 OK`. The browser loads nothing from elsewhere, whatever the page says.
pub fn answer(mut stream: &TcpStream, status: &str, body: &str) -> io::Result<()> {
    let kind = if body.starts_with("<!DOCTYPE html>") {
        "html"
    } else {
        "plain"
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\n\
        Content-Type: text/{kind}; charset=utf-8\r\n\
        Content-Length: {}\r\n\
        Content-Security-Policy: default-src 'self' 'unsafe-inline'\r\n\
        Cache-Control: no-store\r\n\
        X-Content-Type-Options: nosniff\r\n\
        Connection: close\r\n\r\n{body}",
        body.len()
    )
}
