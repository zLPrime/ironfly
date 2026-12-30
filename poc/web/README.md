# Website

```sh
cargo run --release -p ironfly-web   # then open http://127.0.0.1:8080
```

One website to try the proofs of concept on, with a page for each. Change the input, and Ironfly's result changes, beside that of another tool:

- **`/anonymizer`:** the [anonymizer](../anonymizer/README.md), beside Microsoft's.
- **`/validator`:** the [validator](../validator/README.md), beside HL7's.

```text
browser ── web (Rust, axum) ─┬─ Ironfly, in the same process
                             ├─ hl7        Java: validator_cli.jar server
                             └─ microsoft  .NET: ASP.NET around Microsoft's library
```

## The other tools

Each is a service that stays running, in a container. Without it, its place says `hl7 isn't running, or still starting`, and Ironfly still works.

```sh
docker build -t ironfly-microsoft poc/web/microsoft
docker run --rm --read-only -p 127.0.0.1:8081:8080 ironfly-microsoft
```

```sh
docker build -t ironfly-hl7 poc/web/hl7
docker run --rm --read-only --log-driver none -p 127.0.0.1:3000:3000 --entrypoint java ironfly-hl7 -jar validator_cli.jar server 3000 -allowNetworkAccess -version 4.0.1 -tx n/a -txCache n/a -no-http-access -disable-default-resource-fetcher
```

On its own, the image of HL7 listens only inside its container, so the second command starts it with `-allowNetworkAccess`. It would log a part of invalid JSON, so its log is off.

**A new tool** is a service and an entry in `TOOLS`, such as `hl7=http://127.0.0.1:3000/validateResource`. Its options are in the address. `POST /api/hl7` forwards the text unchanged and returns the answer as text. The browser can only name a tool, never an address.

**HL7 checks one resource at a time.** Most take less than a second, but a visitor with a large Bundle holds up the others. After 25 s it stops and warns that issues may be missing.

## Settings

| Environment variable | By default | |
|---|---|---|
| `LISTEN` | `127.0.0.1:8080` | Where it can be reached: only from this computer |
| `SITE` | | Its address where it is hosted, such as `https://ironfly.example.org`. Then it answers only there, and each page says not to enter real patient data |
| `TOOLS` | `hl7` at port 3000, `microsoft` at 8081 | The services, as `name=address`, separated by spaces |
| `SECONDS` | `30` | How long a service may take. Then it is given up, and the page says so |

## The pages

- **Ironfly runs after each change,** without a button. The other tool waits until nobody types: 0.4 s in the anonymizer, 0.8 s in the validator. An answer to an older text is dropped.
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

## Protections

The input may be real patient data.

- **Only its own pages are answered:** a request whose `Host` or `Origin` isn't the website's own is refused, so another website can't use it.
- **The browser loads nothing from elsewhere,** by the header `Content-Security-Policy`.
- **Nothing is kept:** the website writes no file and logs no input, and `Cache-Control: no-store` says so to browsers and proxies.
- **Over 50 MB,** a request is refused without waiting for all of it.
- **Input only goes to the services in `TOOLS`,** never through a proxy or to where a service redirects.

There are no accounts, and no limit for each visitor.

## Tests

`cargo test -p ironfly-web` starts the website and talks to it as a browser would, or as another website would try to. It is offline: a made-up service answers instead of HL7's and Microsoft's.
