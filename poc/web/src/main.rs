//! The website of the proofs of concept: `cargo run --release -p ironfly-web`, then open <http://127.0.0.1:8080>.
//!
//! It shows what Ironfly makes of a resource, beside what another tool does, which runs as a service.
//! These environment variables change it:
//!
//! - `LISTEN=127.0.0.1:8080`: where it can be reached. By default, only from this computer.
//!   It answers only as `127.0.0.1` or `localhost`. For any other name or address, it also needs `SITE`.
//! - `SITE=https://ironfly.example.org`: its address where it is hosted. Then it answers only there,
//!   and says not to enter real patient data.
//! - `TOOLS="hl7=http://127.0.0.1:3000/validateResource microsoft=http://127.0.0.1:8081/anonymize sof-js=http://127.0.0.1:8082"`: the services.
//!   By default these, with the options for HL7 that `TOOLS` below has.
//!   `POST /api/hl7` forwards the text to the address of `hl7`, and returns the answer.
//! - `SECONDS=30`: how long a service may take.

use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Request, State},
    http::{
        HeaderMap, HeaderValue, Method, StatusCode,
        header::{
            CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, HOST, ORIGIN,
            X_CONTENT_TYPE_OPTIONS,
        },
    },
    middleware::{Next, from_fn_with_state},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{MethodRouter, get, post},
};
use ironfly_anonymizer::Rules;
use ironfly_table_maker::View;
use ironfly_validator::{Answers, outcome, validate};
use reqwest::{Client, Url, redirect::Policy};
use serde_json::Value;
use std::{
    collections::HashMap,
    env::{self, VarError},
    fmt::Display,
    process::exit,
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};
use tokio::{net::TcpListener, task::spawn_blocking};
use tower_http::limit::RequestBodyLimitLayer;

/// More than anybody pastes into a page.
const MAX_BYTES: usize = 50_000_000;

/// HL7's has the options of `tests/run-validator.cs`, and gives up a large resource before we do, with the issues it has found.
const TOOLS: &str = "hl7=http://127.0.0.1:3000/validateResource?assumeValidRestReferences=true&allowExampleUrls=true\
    &extension=http://example.org&validationTimeout=25000 microsoft=http://127.0.0.1:8081/anonymize sof-js=http://127.0.0.1:8082";

struct Site {
    /// Its own addresses, such as `http://127.0.0.1:8080`.
    origins: Vec<String>,
    is_hosted: bool,
    tools: HashMap<String, Url>,
    client: Client,
    seconds: u64,
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(why) = run().await {
        eprintln!("{why}");
        exit(2)
    }
}

async fn run() -> Result<(), String> {
    let listen = setting("LISTEN")?.unwrap_or("127.0.0.1:8080".into());
    let tools = setting("TOOLS")?.unwrap_or(TOOLS.into());
    let seconds = setting("SECONDS")?.unwrap_or("30".into());
    let hosted = setting("SITE")?;

    let invalid = |name, value: &str, why: &dyn Display| format!("{name}={value}: {why}");
    if let Some(site) = &hosted {
        // As a browser sends it.
        let origin = web_address(site).map(|url| url.origin().ascii_serialization());
        if origin.as_ref() != Ok(site) {
            return Err(invalid(
                "SITE",
                site,
                &"not like https://ironfly.example.org",
            ));
        }
    }
    let addresses = tools.split_whitespace().map(|tool| {
        let (name, address) = tool.split_once('=').ok_or("not like name=address")?;
        let url = web_address(address)?;
        // We have no TLS.
        let url = Some(url).filter(|url| url.scheme() == "http");
        Ok((name.into(), url.ok_or("only http")?))
    });
    let addresses: Result<_, String> = addresses.collect();
    let addresses = addresses.map_err(|why| invalid("TOOLS", &tools, &why))?;
    let seconds = seconds
        .parse()
        .map_err(|why| invalid("SECONDS", &seconds, &why))?;
    let client = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        // HL7's service closes a connection that waited, just as the next request may come on it.
        .pool_max_idle_per_host(0)
        .timeout(Duration::from_secs(seconds));

    let listener = TcpListener::bind(&listen).await;
    let listener = listener.map_err(|why| invalid("LISTEN", &listen, &why))?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    let is_hosted = hosted.is_some();
    let site = Arc::new(Site {
        origins: hosted.map_or_else(
            || {
                ["127.0.0.1", "localhost"]
                    .map(|name| format!("http://{name}:{}", address.port()))
                    .into()
            },
            |site| vec![site],
        ),
        is_hosted,
        tools: addresses,
        client: client.build().map_err(|e| e.to_string())?,
        seconds,
    });
    println!("http://{address}");
    let served = axum::serve(listener, routes(site)).await;
    served.map_err(|e| e.to_string())
}

fn setting(name: &str) -> Result<Option<String>, String> {
    match env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(VarError::NotPresent) => Ok(None),
        Err(why) => Err(format!("{name}: {why}")),
    }
}

fn web_address(text: &str) -> Result<Url, String> {
    let url = Url::parse(text).map_err(|e| e.to_string())?;
    let is_web = matches!(url.scheme(), "http" | "https");
    is_web.then_some(url).ok_or("not a web address".into())
}

fn routes(site: Arc<Site>) -> Router {
    let file = |kind, text| get(async move || ([(CONTENT_TYPE, kind)], text));
    Router::new()
        .route("/", get(async || Redirect::to("/anonymizer")))
        .route("/anonymizer", page(include_str!("anonymizer.html")))
        .route("/validator", page(include_str!("validator.html")))
        .route("/table-maker", page(include_str!("table-maker.html")))
        .route(
            "/site.css",
            file("text/css; charset=utf-8", include_str!("site.css")),
        )
        .route(
            "/site.js",
            file("text/javascript; charset=utf-8", include_str!("site.js")),
        )
        .route(
            "/api/anonymize",
            post(async |body: String| ironfly(move || anonymize(&body)).await),
        )
        .route(
            "/api/validate",
            post(async |body: String| {
                ironfly(move || Ok(outcome(&validate(&body, &Answers::default())))).await
            }),
        )
        .route(
            "/api/tabulate",
            post(async |body: String| ironfly(move || tabulate(&body)).await),
        )
        .route("/api/{tool}", post(forward))
        // Its own limit is lower, and doesn't look at the length that a request names.
        .layer(DefaultBodyLimit::disable())
        .layer(RequestBodyLimitLayer::new(MAX_BYTES))
        .layer(from_fn_with_state(site.clone(), protect))
        .with_state(site)
}

fn page(html: &'static str) -> MethodRouter<Arc<Site>> {
    get(async move |State(site): State<Arc<Site>>| {
        let warning = if site.is_hosted {
            "<span>Don't enter real patient data: it is sent to this server</span>"
        } else {
            ""
        };
        Html(html.replace("{warning}", warning))
    })
}

/// Refuses what doesn't come from our own page, and keeps the browser from loading anything from elsewhere or storing the answer.
async fn protect(State(site): State<Arc<Site>>, request: Request, next: Next) -> Response {
    let mut response = if site.is_ours(request.method(), request.headers()) {
        next.run(request).await
    } else {
        (StatusCode::FORBIDDEN, "only for its own page").into_response()
    };
    for (name, value) in [
        (
            CONTENT_SECURITY_POLICY,
            "default-src 'self' 'unsafe-inline'",
        ),
        (CACHE_CONTROL, "no-store"),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ] {
        let headers = response.headers_mut();
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

impl Site {
    /// Another site can make its own name point to this computer, but the browser still sends that name as `Host`.
    /// With each POST, it sends the site that asks as `Origin`.
    fn is_ours(&self, method: &Method, headers: &HeaderMap) -> bool {
        let mut hosts = headers.get_all(HOST).iter();
        let (Some(host), None) = (hosts.next(), hosts.next()) else {
            return false;
        };
        let is_host = |own: &&String| own.split_once("://").is_some_and(|(_, own)| host == own);
        let Some(own) = self.origins.iter().find(is_host) else {
            return false;
        };
        let mut origins = headers.get_all(ORIGIN).iter().peekable();
        if origins.peek().is_none() {
            return method == Method::GET;
        }
        origins.all(|origin| origin == own)
    }
}

/// Apart from the requests, as a large input takes a while.
async fn ironfly(job: impl FnOnce() -> Result<String, String> + Send + 'static) -> Response {
    match spawn_blocking(job).await {
        Ok(Ok(json)) => json.into_response(),
        Ok(Err(why)) => wrong(why),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// What Ironfly makes of `{"rules":"…","input":"…"}`.
fn anonymize(body: &str) -> Result<String, String> {
    let body: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let (rules, input) = (text(&body, "rules")?, text(&body, "input")?);
    let today = UNIX_EPOCH.elapsed().unwrap_or_default().as_secs() / 86_400;
    Rules::new(rules)?.anonymize(input, today as i64)
}

/// The table that Ironfly makes of `{"view":"…","resources":["…"]}`, such as `{"columns":["value"],"rows":[{"value":75.50}]}`.
fn tabulate(body: &str) -> Result<String, String> {
    let body: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let mut view = View::new(text(&body, "view")?).map_err(|e| format!("view: {e}"))?;
    let resources = body.get("resources").and_then(Value::as_array);
    let resources = resources.ok_or("no resources")?;
    let (mut rows, mut errors) = (Vec::new(), Vec::new());
    for (number, resource) in (1..).zip(resources) {
        let resource = resource.as_str().ok_or("not a text".into());
        match resource.and_then(|json| view.rows(json)) {
            Ok(more) => rows.extend(more.ndjson().lines().map(String::from)),
            Err(why) if resources.len() == 1 => errors.push(why),
            Err(why) => errors.push(format!("resource {number}: {why}")),
        }
    }
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    let header = view.csv_header();
    let columns: Vec<_> = header.trim_end().split(',').collect();
    let columns = Value::from(columns);
    let rows = rows.join(",");
    Ok(format!(r#"{{"columns":{columns},"rows":[{rows}]}}"#))
}

fn text<'a>(body: &'a Value, name: &str) -> Result<&'a str, String> {
    let text = body.get(name).and_then(Value::as_str);
    text.ok_or(format!("no {name}"))
}

/// What the service of that name answers.
async fn forward(State(site): State<Arc<Site>>, Path(name): Path<String>, body: Bytes) -> Response {
    let Some(address) = site.tools.get(&name) else {
        return wrong(format!("no tool {name}"));
    };
    let request = site.client.post(address.clone()).body(body);
    // ASP.NET takes no other type.
    let request = request.header(CONTENT_TYPE, "application/json");
    let answer = async {
        let answer = request.send().await?;
        Ok((answer.status(), answer.text().await?))
    };
    let answer: Result<_, reqwest::Error> = answer.await;
    match answer {
        // As text, so that a browser never shows it as a page.
        Ok((status, text)) if status.is_success() => text.into_response(),
        Ok((status, text)) if text.is_empty() => wrong(format!("{name} answered {status}")),
        Ok((_, text)) => wrong(text),
        Err(why) if why.is_timeout() => wrong(format!(
            "took too long, so it was given up after {} s",
            site.seconds
        )),
        Err(_) => wrong(format!("{name} isn't running, or still starting")),
    }
}

fn wrong(why: String) -> Response {
    (StatusCode::UNPROCESSABLE_ENTITY, why).into_response()
}
