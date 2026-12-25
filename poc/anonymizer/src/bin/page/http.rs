//! As much of HTTP as the page needs. Each connection carries one request.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::TcpStream,
    time::Duration,
};

pub struct Request {
    /// Such as `POST /run`.
    pub target: String,
    /// Names in lower case.
    headers: Vec<(String, String)>,
    pub body: String,
}

const MAX_HEAD: u64 = 16_000;
/// More than anybody pastes into a page.
const MAX_BODY: u64 = 50_000_000;

/// `None` for anything but a complete, valid request.
pub fn read(stream: &TcpStream) -> Option<Request> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .ok()?;
    let mut reader = BufReader::new(stream.take(MAX_HEAD));
    let mut lines = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        match line.strip_suffix("\r\n")? {
            "" => break,
            line => lines.push(line.to_string()),
        }
    }
    let (target, _) = lines.first()?.split_once(" HTTP/1.")?;
    let headers = lines.iter().skip(1).map(|line| {
        let (name, value) = line.split_once(':')?;
        Some((name.to_ascii_lowercase(), value.trim().to_string()))
    });
    let mut request = Request {
        target: target.into(),
        headers: headers.collect::<Option<_>>()?,
        body: String::new(),
    };
    if target.starts_with("POST ") {
        let length = request.header("content-length")?.parse().ok()?;
        if length > MAX_BODY {
            return None;
        }
        reader.get_mut().set_limit(length);
        reader.take(length).read_to_string(&mut request.body).ok()?;
        if request.body.len() as u64 != length {
            return None;
        }
    }
    Some(request)
}

impl Request {
    /// `None` if it is missing, or there several times.
    fn header(&self, name: &str) -> Option<&str> {
        let mut values = self.headers.iter().filter(|(n, _)| n == name);
        let value = values.next().map(|(_, value)| value.as_str());
        value.filter(|_| values.next().is_none())
    }

    /// Whether it comes from our own page. A site can make its own name point to this computer, but the browser still
    /// sends that name as `Host`. It sends the site that asks as `Origin`, always with a POST.
    pub fn is_ours(&self, port: u16) -> bool {
        let hosts = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
        let Some(host) = self
            .header("host")
            .filter(|h| hosts.iter().any(|ours| ours == h))
        else {
            return false;
        };
        match self.header("origin") {
            Some(origin) => origin.strip_prefix("http://") == Some(host),
            None => {
                let has_origin = self.headers.iter().any(|(name, _)| name == "origin");
                !has_origin && self.target.starts_with("GET ")
            }
        }
    }
}

/// `status` is such as `200 OK`, and `kind` such as `text/html`.
pub fn answer(mut stream: &TcpStream, status: &str, kind: &str, body: &str) -> io::Result<()> {
    // The browser then loads and sends nothing outside this page, and keeps no patient data.
    let head = format!(
        "HTTP/1.1 {status}\r\n\
        Content-Type: {kind}; charset=utf-8\r\n\
        Content-Length: {}\r\n\
        Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; \
        base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n\
        Cross-Origin-Resource-Policy: same-origin\r\n\
        X-Content-Type-Options: nosniff\r\n\
        Cache-Control: no-store\r\n\
        Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())
}
