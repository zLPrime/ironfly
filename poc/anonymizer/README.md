# Anonymizer

A separate crate, `ironfly-anonymizer` in `poc/anonymizer/`, removes personal data by the rules of [Microsoft's tool](https://github.com/microsoft/Tools-for-Health-Data-Anonymization):

```json
{
  "fhirPathRules": [
    { "path": "nodesByType('HumanName').use", "method": "keep" },
    { "path": "nodesByType('HumanName')", "method": "redact" },
    { "path": "nodesByType('date')", "method": "dateShift" }
  ],
  "parameters": { "dateShiftKey": "123" }
}
```

```text
"name": [{ "use": "official", "family": "Chalmers" }]   ->   "name": [{ "use": "official" }]
"birthDate": "2000-01-01"                               ->   "birthDate": "2000-02-11"
```

```rust
let rules = Rules::new(rules_json)?;                     // Err: the first rule it can't follow
let anonymous = rules.anonymize(patient_json, today)?;   // `today` in days since 1970-01-01, to know who is over 89
```

Both errors are text. The library has no files, network, processes or clock: the command line and the web page only call it.

- **The first rule that matches an element decides,** also for everything inside it. Later rules skip it.
- **Each nested resource** has the rules applied on its own: `Patient.name` also means the Patients in a Bundle.
  Paths from the resources around it, such as `Bundle.entry.resource.name`, go first, wherever they are in the list: after `Patient.name` with `redact`, `Bundle.entry.resource.name` with `keep` still keeps the names in a Bundle. Microsoft's tool does so too.
- **Redacting what is around a resource doesn't redact the resource:** after `Bundle.entry` with `redact`, the Patient in it still has its name. Use rules for what is inside, such as `nodesByType('HumanName')`. Microsoft's tool does the same.
- **An element left empty** is removed, and so is an extension left without its `url` or value, which R4 [doesn't allow](https://hl7.org/fhir/R4/extensibility.html#Extension).
- **`meta.security`** of each resource, except contained ones, tells what was done to it, such as `REDACTED`. What `Bundle.entry.resource.name` did is only told in the Bundle, as in Microsoft's tool.

**What it can't follow is an error,** never ignored: ignoring a rule would leak what it hides. So only these work:

| Path | Matches |
|---|---|
| `Patient`, `Resource` | Each Patient, or each resource |
| `Bundle.entry.resource.name`, `Medication.contained` | Also into nested resources. A whole one is without those inside it, and stays, though empty |
| `Patient.contact.name`, `Resource.id` | That element. `Observation.value` is the choice `value[x]`, of any type |
| `nodesByType('HumanName')`, also after `Patient.` | Every element of that type, except those of nested resources |
| `.where(city='KeepTest')`, `.where(id.exists())` | Only those with this text, or with this element |

- **An element or a resource R4 doesn't have,** such as `Patient.nmae`, matches nothing, as in Microsoft's tool: its own sample rules have some. So check the result.
- **A type that no element has,** such as `nodesByType('Date')` for `date`, is an error. In Microsoft's tool it matches nothing, so the dates stay readable.

| Method | What it does |
|---|---|
| `keep` | Nothing |
| `redact` | Removes the value, or leaves the part that a parameter below allows |
| `dateShift` | Moves a date by up to 50 days, the same for a whole file, and sets its time to 0. The days come from `dateShiftKey` and the `id` of the outermost resource. A date without a day is redacted, as is one over 89 years ago. Anything but a date is an error |
| `cryptoHash` | HMAC-SHA256 with `cryptoHashKey`: see [Hashing](#hashing) |
| `substitute` | Puts `replaceWith` there, but keeps what an earlier rule decided inside it, except in a nested resource. A decimal needs quotes: `"75.50"`. For a whole resource it is an error, as it is if what was kept has extensions or list items inside |
| `generalize` | Only for an integer: `"cases": { "$this>=0 and $this<20": "20" }`. The first case that holds decides. One without a case is removed |

| Parameter | What `redact` leaves |
|---|---|
| `enablePartialDatesForRedact` | The year of a `date` or `dateTime`, unless over 89 years ago |
| `enablePartialAgesForRedact` | An `Age` up to 89 |
| `enablePartialZipCodesForRedact` | The first three characters of a `postalCode`, unless in `restrictedZipCodeTabulationAreas`. Every other digit becomes 0, but letters stay |

- **The `id` counts as it is when the first `dateShift` rule matches** in the outermost resource, or after all rules if none does there. In Microsoft's tool, a rule that changes the `id` later can still change the days, so that dates in one file move differently.
- **What `dateShift` can't move,** such as a name, is an error, also in an extension on a date, except its `url`. Microsoft's tool leaves such a value readable, and no later rule removes it. For extensions, put a rule before.
- **A value can't go without what is inside it:** if an earlier rule keeps the extension on a `birthDate`, then `redact` on the `birthDate` is an error. Microsoft's tool removes only the date. Ironfly [can't yet](../../docs/api-requests.md#remove-a-value-but-not-its-metadata).
- **A key is needed** by each method that uses one. Microsoft's tool makes up a random one instead.
- **`processingErrors`:** if a rule can't do its work, such as `generalize` on a name, `raise` gives the error and `skip` an empty resource.

## Hashing

With the `cryptoHashKey` `123`, in lowercase hex:

```text
"id": "23"                  ->   "id": "c846593cc9ec1e3a2126c5aa321f8e1c2246f976ffd8f1b9c0fe75a1e26c985d"
"reference": "Patient/23"   ->   "reference": "Patient/c846593cc9ec1e3a2126c5aa321f8e1c2246f976ffd8f1b9c0fe75a1e26c985d"
```

In `Reference.reference`, only the id is hashed, so it still leads to its resource:

| Reference | Result |
|---|---|
| `Patient/23`, `http://x.org/fhir/Patient/23/_history/2` | `Patient/c846…`, `http://x.org/fhir/Patient/c846…/_history/2` |
| `#p1`, but `#` alone stays | `#a10e…`, the hash of `p1` |
| `urn:uuid:c757…`, `urn:oid:1.2.3` | `urn:uuid:2497…`, `urn:oid:e7ea…`, the hash of what follows the second colon |
| Any other, such as `Nonsense/23`, `Patient/a_b` or `Patient?identifier=5` | The hash of the whole text |
| `http://x.org/fhir/Patient/23/Observation/5`, with another type before | The hash of the whole text, or `23` would stay readable |

- **On an element with others inside,** such as `Observation.subject`, it hashes each value inside: also `type` and `display`.
- **What can't hold a hash is an error:** a date, a number, a boolean, or the `url` of an extension, which R4 [needs absolute](https://hl7.org/fhir/R4/extensibility.html#Extension).

## Command line

```sh
cargo run --release --bin anonymize -- -i patients -o anonymous -c rules.json
```

anonymizes each `.json` file of a folder. The options are those of Microsoft's tool, in this order.

- **An error in one file** doesn't stop the others. It gets no result, and the exit code is 1. It is 2 if nothing could start, such as with a wrong rule.
- **No file is overwritten:** one that exists is an error, so naming one folder twice doesn't lose the input.

## Web page

```sh
cargo run --release --bin page   # then open http://127.0.0.1:8080
```

shows the rules, the input, Ironfly's result and Microsoft's side by side, with the lines that differ marked and counted. It runs again after each change. A click on the strip at the left hides the rules, or shows them again.

- **The other tool** is the first of `poc/anonymizer/tools.txt`: see [Tests](#tests). The page can only name it, never send a command.
  If it runs for over 30 seconds, it is stopped, and the page says so.
- **Only for this computer:** it listens on `127.0.0.1`, loads nothing from elsewhere, and refuses a request whose `Host` or `Origin` isn't its own, so another website can't use it.
- **Patient data** is in `target/` while a tool reads it, and is deleted after the run.

## Tests

```text
microsoft | dotnet … Microsoft.Health.Fhir.Anonymizer.R4.CommandLineTool.dll -i {input} -o {output} -c {rules}
```

`poc/anonymizer/tools.txt` has a line for each tool to compare the anonymizer with: its name, and its command. A new tool needs only a line, if it reads the same rules.
`dotnet run poc/anonymizer/tests/compare.cs` runs each, and the [web page](#web-page) the first. The command also downloads Microsoft's tool, so run it before the page.

- **Microsoft's own tests,** 38 with R4 rules, pinned to a commit: the result must be the expected one, or an error where they expect one. The inputs of two aren't valid R4, so Ironfly must refuse them.
  One of them, `patient-generalize`, hides a gap: its rules turn text such as `en-US` into `en`, and Ironfly's `generalize` only takes integers.
- **The official examples,** except definitions such as a ValueSet: with Microsoft's sample rules, both must give the same result.
- **Time:** for many files in one run. For one, the start of the program would take most of it.

It settles three differences for every example, because R4 allows both or the other tool's isn't valid: spaces around text, which Microsoft's tool removes, an instant written `+00:00` for `Z`, and an extension that lost its `url`.

**Microsoft's tool** is version 4.2.2, for .NET 6. `--roll-forward Major` runs it on .NET 10. Its odd ways, so that nobody has to read its source:

- **One file it can't read ends the run,** with a crash and an exit code other than 0. So each test has a run of its own, and `stops` in `poc/anonymizer/tests/compare.cs` lists the examples left out, such as one with exponents.
- **It writes what isn't valid R4,** such as an extension without `url`, or a hash as a `birthDate`. Ironfly removes the first, and reports the second.
- **It changes what no rule names:** spaces around text, and how `meta.lastUpdated` is written.
- **Without a key** it takes a random one, so its results change with each run. Ironfly reports the missing key.
- **It doesn't know a choice by its name in JSON,** such as `Observation.valueQuantity`. Ironfly does.
- **It hashes three odd references differently,** and leaks an id in the last:

  | Reference | Microsoft's tool | Ironfly |
  |---|---|---|
  | `urn:uuid:` or `urn:oid:`, with nothing after it | The hash of the whole text | `urn:uuid:6d6c…`, so the prefix stays |
  | `http://x.org\fhir/Patient/23`, with a backslash before the type | `http://x.org\fhir/Patient/c846…` | The hash of the whole text |
  | `http://x.org/fhir/Patient/23/Observation/5`, with another type before | `http://x.org/fhir/Patient/23/Observation/bc49…` | The hash of the whole text |

`cargo test` covers the rest offline. `poc/anonymizer/tests/cases.txt` is a table of rules, inputs and results:

```text
rules Patient.birthDate dateShift
in    Patient "id":"example","birthDate":"2000-01-01"
out   Patient "meta":{"security":[@PERTURBED]},"id":"example","birthDate":"2000-02-11"
```
