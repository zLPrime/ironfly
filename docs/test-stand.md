# Test stand

## How a test works

Test files live in `tests/corpus/`. Each has one line in `cases.txt`:

```text
# file                  | expect                                                         | source     | checks
patient/two-names.json  | ok                                                             | R4 Patient | name order
invalid/two-values.json | MULTIPLE_CHOICES Observation.value[x]                          | R4 Formats | only one value[x]
invalid/two-errors.json | UNKNOWN_ELEMENT Patient.colour, INVALID_TYPE Patient.active    | Our spec   | both reported
missing/primitive.json  | MISSING_ELEMENT Observation.status                             | R4 Observation | a primitive
```

The source says where the file comes from:

- **`R4 Patient examples`, `R4 Observation examples`:** an unchanged copy of the official example with the same name, from the [R4 (4.0.1) examples](https://hl7.org/fhir/R4/examples-json.zip) that `tests/examples.cs` pins by hash. These are the files in `official/`.
- **`R4` and a page, such as `R4 Datatypes`:** written by us for a rule on that page of [R4](https://hl7.org/fhir/R4/), here [datatypes.html](https://hl7.org/fhir/R4/datatypes.html).
- **`RFC 8259`:** written by us for a rule of [JSON](https://www.rfc-editor.org/rfc/rfc8259) itself.
- **`Our spec`:** written by us for a choice in [spec.md](spec.md) that R4 leaves open, such as reporting every error, or a limit.

Files outside `tests/corpus/` are downloaded or generated. The sections below say from where.

`cargo test` runs every case, offline:

- **`ok`:** parse, `validate`, write, and compare with the input. Property order may differ; number text may not.
- **Errors:** the category and path of each, separated by `, `, in the order the parser reports them. The parser must report exactly these.
  A file with errors of `validate`, such as `MISSING_ELEMENT`, must also be written back the same, like one that is `ok`.
- **`todo` in front:** not built yet. The run fails if it passes, so old marks get removed.

Round-trip alone would pass a parser that only copies JSON. So our own files that parse also have a `.tree` file with the expected tree, in the format shown in [spec.md](spec.md):

```text
Patient
  text: Narrative
    status: code = empty
  name: HumanName
    given: string = Peter
    given: string
      id: string = a1
```

- **Repeating elements** get one line per item.
- **Primitive metadata** goes under its element. Without a value, there is no `=`.
- **Strings** use JSON escapes, without the quotes.

The limits on size and values have their cases in `tests/limits.rs`, which generates the text: the files would be too large to commit.

## Every suite at once

`dotnet run tests/report.cs` runs them one after another, in about 20 minutes, and fails if any does:

```text
cargo test                     passed  00:14  394 passed, 0 todo, 0 failed; 3506 passed, 0 failed
dotnet run tests/firely.cs     passed  00:06  394 files, 60 settled, 0 unsettled or stale
...
cargo bench --bench speed      passed  01:13  5 met, 2 unknown: only Linux tells
dotnet run tests/synthea.cs    left out: it takes about an hour, so run it yourself
dotnet run tests/terminology.cs  left out: it needs the network, so run it yourself
```

- **`cargo test`** counts the cases, then the [mutations](#mutations). Its other tests count only if they fail.
- **A suite that can't run**, such as without the validator, fails too.
- **Findings** of a failed suite follow the summary. `target/report` keeps all that each printed.
- **Speed:** do nothing else on the machine meanwhile, or its targets may be missed.

## What to cover

| Area | Cases |
|---|---|
| Basics | Simplest Patient and Observation, every primitive, every complex type |
| Choices | Every alternative of each choice element |
| Arrays | One item, many items, order, empty |
| Decimals | `75`, `75.5`, `75.50`, `0.001`, `-1.0` |
| Primitive metadata | Value and metadata, metadata only, arrays with gaps |
| Extensions | Simple, complex, nested, several, modifier |
| Errors | Every category in the spec |
| References and codes | Each way to tell a reference's type; a `code` and a `CodeableConcept`, right and wrong. [Mutations](#mutations) have every one of R4 |
| Realistic | All official R4 Patient and Observation examples |

## Who decides what is right

1. **The R4 specification** has the final word.
2. **Firely** round-trips the same files. It checks our tests before our parser exists.
3. **The HL7 validator** confirms that valid files are valid FHIR. Only its errors count: its warnings are advice, or need a terminology server.

Firely (`dotnet run tests/firely.cs`) and the validator (`dotnet run tests/validator.cs`) run with pinned versions, on demand and in CI whenever the test files or these checks change. `global.json` keeps them on .NET 10: on .NET 11, Firely accepts `24:00`. If they disagree with us, check the specification.

- **Firely** must reject each error file. Where it or we find errors in several places, it must find the same places.
  It must miss the same required elements as `validate`, and find the same wrong codes, except in a `CodeableConcept`. It doesn't check references.
- **The validator** must report each error of a file with several, at its path or, for an unknown property, at its parent.
  It reports more, because it also validates. In a file that parses, it must find the same errors as `validate`.
  Its option `-assumeValidRestReferences` lets it read the type in `Patient/1`, as we do.

Never change an expected result just to make tools agree.

`dotnet run tests/examples.cs` round-trips every official R4 JSON example, and the 557 Bundles of Synthea's R4 sample data, through Ironfly and Firely.
Like the validator, they are pinned and hashed, and not committed. CI runs it whenever the code or the checks change.
For each file both read, it also compares the missing elements and wrong codes each finds, and the code, value, unit, effective date and subject of every Observation in it, nested ones too.

`dotnet run tests/hl7.cs` does the same with every R4 JSON file of [HL7's test cases](https://github.com/FHIR/fhir-test-cases) for validators.
Many are broken on purpose, so there is no list of what we expect: Ironfly, Firely and the validator must agree, or the difference is settled.
The test cases record what the validator found, so it doesn't run. Only its errors about structure count, and those about what `validate` reports.

`dotnet run tests/synthea.cs` runs the validator on Synthea's Bundles. CI doesn't: it takes about an hour, and nothing it reads changes.

## Terminology

```text
coding.json | INVALID_CODE Observation.code.coding[0] | R4 Datatypes | a code LOINC doesn't have
```

`tests/terminology/` has its own `cases.txt`, in the same format, for what `validate_with` reports.
`codes.txt` there answers its questions: a few codes of LOINC, UCUM and others. So `cargo test` stays offline.

`dotnet run tests/terminology.cs` asks [tx.fhir.org](https://tx.fhir.org), HL7's terminology server, instead. It compares what `validate_with` reports with the validator, which asks the same server:

- **Files:** these cases, and official examples: each with a wrong code, and enough others to have every question once.
- **By hand only:** it needs the network, and an answer can change with a new version of LOINC and the like.
- **`target/terminology`** keeps the answers. With them it takes about 3 minutes, without about 15. Delete it to ask again.

## Mutations

```text
{"active": true}   ->   {"active": null}   INVALID_TYPE Patient.active
```

`tests/mutations.rs` breaks each valid test file in known ways, one at a time, such as with a `null`, an empty array, an unknown element or a second key.
`cargo test` expects exactly the matching error, at its path. A new valid file is broken too, without a line in `cases.txt`.
`dotnet run tests/mutations.cs` checks that Firely rejects each, and that the validator reports it at the same place.

It also removes each element. The file must then still be valid, or lack exactly that element: Firely and the validator must agree on which.

For every reference and required value set in `r4.txt`, it makes the smallest resource that has it, with a wrong value:

```text
code(administrative-gender)   ->   {"resourceType": "Patient", "gender": "ironfly"}   INVALID_CODE Patient.gender
```

One Bundle has every code that is allowed, and another every type a reference may have. Both tools must find nothing wrong with those codes and types.

## Building and editing

```text
Patient.name[0].given[1]   ->   remove it: what is left parses, or it is an error and nothing changed
```

`tests/rebuild.rs` builds each valid test file again from code, and expects the same JSON.
It also removes each element and item, one at a time, and sets a few elements below each, most of which don't fit there.
`tests/edit.rs` has the cases for the rest of the [spec](spec.md#creating-and-editing).

## Typed classes

```rust
patient.active().set("yes")   // Must not compile
```

- **`typed/tests/usage.rs`, `new.rs` and `edit.rs`** do the jobs of `tests/usage.rs` and `tests/edit.rs` with classes.
- **`typed/tests/classes.rs`** compares the generated classes with `r4.txt`: each type that isn't abstract, in order, with every element.
- **`Mistakes` in `typed/src/lib.rs`** has the code that must not compile, as doc tests, beside like code that must.
  Only nightly Rust checks that it fails for the right reason, such as `E0277`: `cargo +nightly test --doc -p ironfly-typed`.
- **The README's examples** are doc tests of `ironfly-typed` too, as one needs it.

`cargo test` runs all of these, because `Cargo.toml` lists both crates as default members.

## Anonymizer

```text
microsoft | dotnet … Microsoft.Health.Fhir.Anonymizer.R4.CommandLineTool.dll -i {input} -o {output} -c {rules}
```

`poc/anonymizer/tools.txt` has a line for each tool to compare the [anonymizer](spec.md#anonymizer) with: its name, and its command. A new tool needs only a line, if it reads the same rules.
`dotnet run poc/anonymizer/tests/compare.cs` runs each, and the [web page](spec.md#web-page) the first. The command also downloads Microsoft's tool, so run it before the page.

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

## Validator

```text
hl7 | dotnet run poc/validator/hl7.cs -- {input} {output}
```

`poc/validator/tools.txt` has a line for each tool to compare the [validator](spec.md#validator) with. A new one needs only a line, if it writes an OperationOutcome for each file with the texts of the HL7 validator.
`dotnet run poc/validator/tests/compare.cs` takes about 4 minutes. Both must find the same rules of R4 broken at the same places, and the same references to a wrong type:

- **Our cases:** each line of `poc/validator/tests/cases.txt`, such as `pat-1 contact[1] | Patient "contact":[…]`.
- **The official examples,** except each StructureDefinition and files over 1 MB, which take two thirds of the time. `-- all` adds them, and takes 12 minutes.
- **HL7's test cases,** which record what its validator found. They don't record `dom-6`.
- **`not read`** marks a file that Ironfly can't parse, so there is nothing to compare. The suites for parsing settle those.

A settled difference says who alone reports what, such as `only hl7 per-1 | Patient "name":[…]`. The validator follows R4, or a rule's words where its FHIRPath can't work, as in `app-4`, which has `no-show` for the code `noshow`.

**The HL7 validator's odd ways,** so that nobody has to find them again:

- **A FHIRPath that gives nothing counts as broken,** such as `kind != 'instance'` without a `kind`, or `2012-03 <= 2012`.
- **Some rules have texts of their own,** without a name: `dom-3`, errors in a narrative, and references to a wrong type. `dom-3` is at the contained resource, not at the one around it.
- **It compares numbers without their units** in `rng-2`.
- **LOINC codes of vital signs,** such as `29463-7`, make it apply a profile too, so it reports more than R4's own rules.
- **Loading takes about 10 s,** and minutes on the very first run.

`cargo test` covers the rest offline.

## Fuzzing

A fuzzer mutates the test files into new texts, and keeps those that reach new code.
`fuzz/fuzz_targets/round_trip.rs` checks for each text that:

- `parse` never panics, and takes at most 10 seconds.
- A text that parses is written as the same JSON, which parses to the same tree.
- Reading its values, `validate` and `validate_with` never panic.

CI does this for half an hour every night. To run it here:

```sh
dotnet run tests/fuzz.cs                  # For an hour; Ctrl+C stops it sooner
dotnet run tests/fuzz.cs -- 5             # For 5 minutes
dotnet run tests/fuzz.cs -- path/to/file  # Only this text, such as a finding
```

It works the same on Windows and Linux. Besides .NET 10, it needs this once:

```sh
rustup toolchain install nightly --profile minimal
cargo install cargo-fuzz
```

On Windows it also needs the C++ AddressSanitizer, a component of the Visual Studio Installer.

- **Inputs:** `fuzz/corpus/round_trip` keeps each text that reached new code. The next run goes on from them.
- **Findings:** the run stops at the first, saves its text in `fuzz/artifacts/round_trip` and prints `FOUND` with its path. Make it a case first, then fix it.
- **Slow texts:** one that took 10 s or more is saved too, as `slow-unit-…`, and printed as `SLOW`. The run goes on. Time it with the path: if it is fast, the machine was busy, so delete it. Over 10 s is a `timeout-…` finding.
- **More at once:** start it again in another terminal. They share their inputs.

## Speed

`cargo bench --bench speed` times three cases on one thread, and says whether each target is met.
They come from Synthea's sample data, which `dotnet run tests/examples.cs` downloads.

| Case | Target | Measured |
|---|---|---|
| **One request:** a Patient of 3.5 KB | Parsed and written in 0.5 ms | 0.14 ms |
| **Large Bundle:** the largest, 57 MB | Parsed in 3 s | 1.4 s |
| | Written in 1.5 s | 0.55 s |
| | Parsing needs at most 10 times the text in memory | 9.2 times |
| **NDJSON:** the resources of 40 Bundles, 53 MB | Parsed at 20 MB/s or more | 34 MB/s |
| | Written at 40 MB/s or more | 78 MB/s |
| | Parsing needs at most 10 MB, however many lines there are | 4.4 MB |

Measured on Windows 11 with an i7-12700H and nothing else running: other work can double the times.
Memory is what the system gave the process, without the text. The benchmark can only read it on Linux, so a separate program measured it here. CI, on Linux, read 9.5 times for the Bundle and 3.5 MB for NDJSON.

**In CI**, `speed.yml` runs the benchmark of a change and of its base commit in turns, 10 times each, and compares the best times and the memory:

```text
bundle parse          +61.4%  SLOWER
bundle write           -3.2%  ok
```

It fails if anything is over 10% worse. In 30 such runs of the same code on the quiet machine, 10 against 10 differed by up to 5%, so 10% is twice the noise.
A smaller slowdown can pass. If CI's machines turn out noisier, raise the rounds before the limit.
