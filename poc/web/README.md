# Website

```sh
docker compose -f poc/web/compose.yml up --build   # then open http://127.0.0.1:8080
```

One website to try the proofs of concept on, with a page for each. Change the input, and Ironfly's result changes, beside that of another tool:

- **`/anonymizer`:** the [anonymizer](../anonymizer/README.md), beside Microsoft's.
- **`/validator`:** the [validator](../validator/README.md), beside HL7's.
- **`/table-maker`:** the [table maker](../table-maker/README.md), beside `sof-js`, the reference implementation of SQL on FHIR.

```text
browser ── web (Rust, axum) ─┬─ Ironfly, in the same process
                             ├─ hl7        Java: validator_cli.jar server
                             ├─ microsoft  .NET: ASP.NET around Microsoft's library
                             └─ sof-js     Node.js: a process for each request
```

## The other tools

Each is a service that stays running, in a container of its own. Only the website can be reached from outside, and nothing can write to its disk. If a service crashes, Docker starts it again.

Without a service, its place says `hl7 isn't running, or still starting`, and Ironfly still works. HL7's takes some seconds to start. `cargo run --release -p ironfly-web` starts the website alone, without Docker.

**A new tool** is a service in [compose.yml](compose.yml) and an entry in its `TOOLS`, such as `hl7=http://hl7:3000/validateResource`. Its options are in the address. `POST /api/hl7` forwards the text unchanged and returns the answer as text. The browser can only name a tool, never an address.

**HL7 checks one resource at a time.** Most take less than a second, but a visitor with a large Bundle holds up the others. After 25 s it stops and warns that issues may be missing.

**`sof-js` runs in a process of its own for each request,** as a view can keep it busy forever. It is ended after 25 s, or when the visitor leaves. The image is that of the [comparison](../table-maker/README.md#compared-with-the-reference-implementation), so both use the same version.

## Hosting

```sh
echo SITE=https://ironfly.example.org > poc/web/.env
docker compose -f poc/web/compose.yml up --build --detach
```

With a wrong `SITE`, the website doesn't start, and `docker compose -f poc/web/compose.yml logs web` says why.

- **HTTPS comes from a proxy** on the same computer, which forwards to `127.0.0.1:8080` and leaves `Host` as it is. With [Caddy](https://caddyserver.com): `caddy reverse-proxy --from ironfly.example.org --to 127.0.0.1:8080`.
- **Anybody who reaches it can use it:** there are no accounts, and no limit for each visitor. If that is too open, the proxy must limit it.
- **Memory:** at most 2 GB for HL7, and 1 GB each for Microsoft's and `sof-js`. If a resource is too large for one, its place shows the error, and it recovers. The website itself has no limit: a Bundle of tens of MB can take over 1 GB, and so can a small view with several `forEach` beside each other, as each multiplies the rows.

## Settings

With `docker compose`, `.env` only sets `SITE`. `TOOLS` is in [compose.yml](compose.yml), and `LISTEN` in the [Dockerfile](Dockerfile).

| Environment variable | By default | |
|---|---|---|
| `LISTEN` | `127.0.0.1:8080` | Where it can be reached: only from this computer |
| `SITE` | | Its address where it is hosted, such as `https://ironfly.example.org`. Then it answers only there, and each page says not to enter real patient data |
| `TOOLS` | `hl7` at port 3000, `microsoft` at 8081, `sof-js` at 8082 | The services, as `name=address`, separated by spaces |
| `SECONDS` | `30` | How long a service may take. Then it is given up, and the page says so |

## The pages

- **Ironfly runs after each change,** without a button. The other tool waits until nobody types: 0.4 s, or 0.8 s in the validator. An answer to an older text is dropped.
- **An error of a tool** is shown in its place, in red. The other one still works.
- **Texts are shown as text,** never as HTML, and numbers as written: `75.50` stays `75.50`.
- **Light and dark** follow the system. Everything can be reached with the keyboard, and screen readers hear new counts.

**Anonymizer:** rules, input, Ironfly's result and Microsoft's, side by side.

- **Lines that differ** are marked in both results, and counted: `3 differing`. Both have the properties in Ironfly's order, so that only real differences count.
- **A click on the strip at the left** hides the rules, or shows them again.

**Validator:** the resource at the left, with line numbers, and at the right Ironfly's issues above those of HL7, the worst first.

- **Lines with an issue** are marked by the worst: red for an error, amber for a warning, a gray bar for information. A click on an issue selects its line.
- **`only here`** marks an error or warning when the other list has nothing of the same rule at the same path, nor anything else there except another rule. Information isn't compared.
- **Each heading counts:** `6 errors, 2 warnings, 1 note · 1 only here`.
- **No terminology server** is asked, so codes such as LOINC's are only counted.

**Table maker:** the view, the resources, and at the right Ironfly's table above that of `sof-js`.

```text
Ironfly   1 row                     sof-js   1 row, 1 differing
id    patient   value               id    patient   value
"b"   "23"      120.50              "b"   null      120.5
```

- **Resources** are one resource, such as a Bundle, or one on each line (NDJSON). It is NDJSON if there are several lines and each starts with `{`.
- **An error in one resource** is shown instead of the table, not beside the rows of the others. Of several resources, Ironfly names which: `resource 2: INVALID_TYPE Patient.active: …`.
- **Values are JSON,** so that the text `"1"` and the number `1` look different.
- **Columns are compared by name, and shown in Ironfly's order.** Rows count in any order, and numbers as JavaScript reads them: `sof-js` has `120.5` for `120.50`, and loses digits after about 16, which isn't marked.
- **Each difference is marked in both tables, and counted once:** a cell, or a row that only one table has. A row that isn't in the other table is compared with the most similar one there that is left. With over 100 of them, it may be another similar one.

## Protections

The input may be real patient data.

- **Only its own pages are answered:** a request whose `Host` or `Origin` isn't the website's own is refused, so another website can't use it.
- **The browser loads nothing from elsewhere,** by the header `Content-Security-Policy`.
- **Nothing is kept:** the website writes no file and logs no input, and `Cache-Control: no-store` says so to browsers and proxies.
- **Over 50 MB,** a request is refused without waiting for all of it.
- **Input only goes to the services in `TOOLS`,** never through a proxy or to where a service redirects.

## Tests

`cargo test -p ironfly-web` starts the website and talks to it as a browser would, or as another website would try to. It is offline: a made-up service answers instead of the other tools.

CI also starts everything with `docker compose`, and asks each tool once. Then it checks how the table maker's page compares two tables, with the Node.js of `sof-js`:

```sh
docker run --rm --volume ./poc/web:/web:ro --entrypoint node ironfly-sof-js /web/tests/table-maker.mjs
```
