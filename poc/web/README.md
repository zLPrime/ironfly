# Website

**A proposal. Nothing here is built yet.** One website for all proofs of concept, instead of a page and a server for each:

```sh
docker compose -f poc/web/compose.yml up   # everything, then open http://127.0.0.1:8080
cargo run --release -p ironfly-web         # only Ironfly: the other tools show "not running"
```

## Parts

```text
browser ── web (Rust, axum) ─┬─ Ironfly, in the same process
                             ├─ hl7        Java: validator_cli.jar server
                             └─ microsoft  .NET: ASP.NET around Microsoft's library
```

| Part | What we write | Instead of |
|---|---|---|
| `web` | The pages, a route for each job of Ironfly, and one that forwards to the other tools | Two `main.rs`, `http.rs` and `tools.rs` |
| `hl7` | No code: the jar has a server mode, `POST /validateResource` | A new Java process for each change |
| `microsoft` | About 15 lines of C# | A new .NET process for each change |

- **Services stay running,** so they load once. On Windows, HL7's start takes minutes when the virus scanner hasn't seen its files for a while; in a container it can't. Measured here: HL7 answers in 0.03 s instead of 15 to 20 s, Microsoft's in 0.02 s.
- **A new tool** is a container and an entry in `TOOLS`, such as `hl7=http://127.0.0.1:3000/validateResource`. `POST /api/hl7` forwards the text unchanged and returns the answer.
  The browser can only name a tool, never an address.
- **Nothing is written to disk.** Today an HL7 run that is stopped leaves its input in the folder for temporary files. That the HL7 server writes nothing is still to be checked.
- **The command lines and `compare.cs` stay as they are,** with `tools.txt` and `hl7.cs`: they check whole folders.

## Pinned

What the two pages do today. **The website must do the same, and nobody changes a line here without asking first.**

Each line has an id, and a browser test of that name in `tests/pages.cs`. That file also has the values under [Look](#look).
The tests are written first, and must pass on today's pages before the website replaces them.

### Both

- **B1** The example is checked as soon as the page opens.
- **B2** Ironfly runs after each change, without a button.
- **B3** An answer to an older text that arrives late is dropped.
- **B4** Text from the input or a tool is shown as text, never as HTML.
- **B5** What a tool says is wrong is shown in its place, in red, and wraps. The other tool still works.
- **B6** Light and dark follow the system.
- **B7** Long texts and lists scroll in their own box, never the page.
- **B8** The keyboard reaches the rules, texts, results and issues, and shows where it is.
- **B9** Screen readers get the names of the texts and lists, hear new counts, and skip line numbers and seconds.

### Anonymizer

- **A1** Four columns: Rules, Input, Ironfly, Microsoft.
- **A2** A click on the strip at the left hides the rules, which gives their space to the others, or shows them again.
- **A3** Lines that differ are marked in both results, and counted: `3 differing`. After an error there is no count.
- **A4** Both results have the properties in Ironfly's order, indented by 2 spaces.
- **A5** Numbers are shown as written: `75.50` stays `75.50`.
- **A6** Microsoft's tool runs 0.4 s after Ironfly's answer to the last change. Until it is there, the last result stays, and the count is `…`.

### Validator

- **V1** The resource at the left, each line with its number beside it, also after scrolling. Lines don't wrap. At the right, Ironfly's issues above those of HL7.
- **V2** A line with issues is marked by its worst: red for an error, amber for a warning, a gray bar for information.
- **V3** Issues are sorted by severity, the worst first, then by line. Each has its severity, id, path, line and text. HL7's `…/Patient#pat-1` is `pat-1`, and its `resource/*Patient/1*/.value.ofType(Quantity)` is `resource.value`.
- **V4** A click on an issue selects its line and scrolls to it. Without a line, it can't be clicked.
- **V5** `only here` marks an error or warning when the other list has nothing of the same rule at the same path, nor anything else there except another rule. Information isn't compared.
- **V6** Each heading counts: `6 errors, 2 warnings, 1 note · 1 only here`, or `failed`.
- **V7** HL7 runs 0.8 s after the last change, one run at a time. Until then, its list is empty, and its heading says `running…` and counts the seconds.
- **V8** An issue keeps the keyboard focus when the lists are drawn again.
- **V9** Up to 800 px wide, as on a phone, the lists are below the resource, which is 60% of the window high.

### Look

| Id | What | Light | Dark |
|---|---|---|---|
| L1 | Error | `#a3161c` | `#ff9a94` |
| L2 | Line with an error | `#fbdcda` | `#552324` |
| L3 | Warning | `#7a5000` | `#ecc46c` |
| L4 | Line with a warning | `#fff0c4` | `#463812` |
| L5 | Information, line numbers | `#5c5c5c` | `#a8a8a8` |
| L6 | Line that differs | `#ffe2a8` | `#5c4310` |

| Id | What | Value |
|---|---|---|
| L7 | Page | `system-ui`, 15 px. 12 px around it and between the columns, which are equally wide |
| L8 | Headings | 15 px, bold, 28 px high. Their counts aren't bold |
| L9 | JSON | `ui-monospace`, else Consolas, 13 px. In the validator, lines are 19 px high |
| L10 | Boxes | A 1 px gray line, no rounded corners. 8 px inside, but 4 px between line numbers and resource, and 4 px above an issue |
| L11 | Issue | 13 px, with a 4 px bar at its left in the color of its severity. A fatal one is red too |

`tests/pages.cs` has the same values, and compares them, not screenshots, because each system draws its fonts differently.

### Protections

Today's tests of both servers move to the new one, and stay in `cargo test`.

- **P1** A request whose `Host` or `Origin` isn't the website's own is refused.
- **P2** The browser loads nothing from elsewhere: `Content-Security-Policy: default-src 'self' 'unsafe-inline'`.
- **P3** Browsers and proxies keep nothing: `Cache-Control: no-store`. The server logs no input.
- **P4** A request over the limit is refused without waiting for all of it: 50 MB, as today, or less where it is hosted.
- **P5** A tool that takes too long is given up, and the page says so. A tool can't hold up Ironfly's answer.

## New

All that differs from today:

- **N1** A bar at the top of each page: `Ironfly   Anonymizer   Validator`, with the current one underlined. It is 28 px high, with the sizes and colors above.
- **N2** Each tool has its address, `/anonymizer` and `/validator`. `/` leads to the first.
- **N3** Both share `site.css` and `site.js`. So today's test that a page has no `src=` and no `<link` becomes: none that leads elsewhere.
- **N4** A tool that can't be reached is `hl7 isn't running, or still starting`.
- **N5** Where it is hosted, the bar also says: `Don't enter real patient data: it is sent to this server`.
- **N6** HL7 has 30 s too, not 120 s, as it is loaded before.

## Hosting

- **Two images and the web server's,** started by `compose.yml`, on any server with Docker. Only `web` can be reached from outside, and by default only from this computer: `127.0.0.1:8080`.
- **`SITE=https://ironfly.example.org`** tells P1 its own address, and turns on N5. The host, or a proxy such as Caddy, adds HTTPS.
- **HL7 checks one resource at a time:** its server has no more threads. Most take 0.03 s, but a visitor with a large Bundle holds up the others.
- **Visitors don't affect each other:** a code system that one sends doesn't change what the next one gets. Tested with a made-up one, and with 118 examples.
- **Memory:** HL7 took 0.6 GB after its start here, so about 2 GB in total is a first estimate.
- **HL7 only listens on its own container's `127.0.0.1`,** so it shares the network of `web`. Its FHIR packages are put into the image, and it runs with `-no-http-access`.
- **No accounts and no limit per visitor.** Whoever hosts it in public needs one, such as in the proxy.

## Dependencies

| New | Where | Why |
|---|---|---|
| `axum`, with `tokio` and `tower-http` | `poc/web` | The usual web framework in Rust. It replaces our own HTTP, limits and time limits |
| `reqwest`, without TLS | `poc/web` | Forwards to the services |
| ASP.NET Core | `poc/web/microsoft` | Part of the .NET SDK we already use |
| `Microsoft.Playwright` | `poc/web/tests` | Runs the browser tests. It downloads a browser |

`ironfly` itself keeps its only dependency.
