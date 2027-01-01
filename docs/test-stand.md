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

## Lost tests

`dotnet run tests/lost-tests.cs` lists the tests that a branch loses, commit by commit:

```text
e6caf1a Make the page one file, and compare in it
  other_sites_are_refused: checks less
  the_page_loads_nothing_from_elsewhere: gone
```

A person has to agree to each loss, twice:

- **At the commit:** `.githooks/pre-commit` refuses it, and prints how to commit it anyway: `TESTS_REMOVED="other_sites_are_refused" git commit ...`, with the name of each lost test. An amend is compared with the commit it replaces. When an agent runs that, or `--no-verify`, Claude Code asks the user first: `.claude/ask-tests-removed.sh`.
- **In the pull request:** CI fails if it lists any, unless it has the label `tests removed`. The label counts for the whole pull request, also for what is pushed later. Claude Code asks before an agent adds it.

Claude Code turns the hook on when a session starts. Without it: `git config core.hooksPath .githooks`.

What counts:

- **`gone`:** a `#[test]` with this name, a `cases.txt`, or a program in `tests/` isn't there anymore. A `#[test]` may move to another file, but not change its name. The others may do neither.
- **`checks less`:** a test has fewer `assert…!`, lost its `#[should_panic]`, or is ignored or left out of some builds. Or a `cases.txt` has fewer cases that aren't `todo`. Tests with the same name count together.
- **Each commit counts, not only the sum:** otherwise new tests hide lost ones, and a test written and deleted in the same pull request never shows. What a later commit brings back isn't lost.
- **What it can't see:**
  - An assertion or a case that now expects something else, a shorter list that a test loops over, or a `return` before the assertions.
  - A check in a helper function or in a `.cs` program, or one after a raw string with a line that starts with `}`.
  - A file that isn't built anymore, such as after `mod tests;` is deleted, or a job or step deleted from CI.
- **What it can't stop:** an agent that sets out to get around it, such as by changing the hook or the workflow, or by adding the label from a script. CI takes only `tests/lost-tests.cs` from the base.
  Git doesn't run the hook for a rebase, a revert, a cherry-pick or a merge without conflicts, so only CI sees those.

`dotnet run tests/lost-tests-cases.cs` checks the script, the hook and what Claude Code asks about.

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

## FHIRPath

```text
name.given.join(',') => 'Peter,James,Jim'
name.nmae => ERROR 5 R4 has no element nmae
```

`fhirpath/tests/cases.txt` has a small resource, then what each path finds in it, or where it is wrong and why. A constant there is named by its text, such as %`2012-03`. `fhirpath/tests/usage.rs` is for what programs do: constants, functions, and going on from what a path found.

`dotnet run tests/fhirpath.cs` compares it with HL7 and Firely, in about a minute and 4 GB, also in CI. `fhirpath/tests/answers.rs` evaluates the paths for it:

```text
UNSETTLED  testPrecedence2 => boolean false: 1+2*3+4 = 11
  HL7: boolean true
315 passed, 1437 refused
What was refused: 181 is, 146 a unit, 78 |, ...
```

- **HL7's tests:** the 1,761 FHIRPath tests for R4 of the [test cases](https://github.com/FHIR/fhir-test-cases/blob/1.9.1/r4/fhirpath/tests-fhir-r4.xml) that `tests/hl7.cs` also uses. Firely turns their XML into JSON.
  Each passes, is refused with an error because Ironfly doesn't support it, or is settled. The suite says which must fail.
  The number that pass is fixed in the file, as a part that breaks would only be refused. Raise it when Ironfly supports more.
  79 refused ones need only `=`, `!=` or an order: 38 of whole elements, such as `name = name`, and 41 of dates and times that R4 doesn't allow.
- **Settled:** a finding with its result, such as `testHackerDeepOperators => integer 20001`. Another result is a new finding.
- **Dates:** Ironfly doesn't read `@2012-04-15`, so there a constant has that value. One that R4 doesn't allow, such as `10:30`, is refused.
- **Constants:** the tests also get those that [FHIR defines](https://hl7.org/fhir/R4/fhirpath.html#vars) and they use, such as `%sct`. `%resource` is refused, as a constant can't be an element.
- **Firely:** about 1.5 million paths on the official examples: each element there is, and the operators and functions that fit it. Both must find the same, with the same types, though FHIR's `string` and a computed text look the same.
  Firely must read the file. If both give an error, that counts as the same.
  Not asked: operators on a choice that has several types in one file, as Firely then gives nothing where we give an error, and `ofType(BackboneElement)`, which is abstract.
  Nor `first()`, `exists(…)` with a criterion, `ofType` with another type, or `=` of two lists. `cases.txt` and HL7's tests have those.
  Nor boundaries, as Firely [doesn't round them](https://github.com/FirelyTeam/firely-net-sdk/pull/3725) yet: its `1.587.highBoundary(2)` is `1.5875`.
  The zeros at the end of a division don't count, as in `12500.00 / 4`.

`dotnet run tests/sql-on-fhir.cs` runs [SQL on FHIR's tests](https://github.com/FHIR/sql-on-fhir.js/tree/main/tests), pinned and hashed, also in CI. They expect the rows of a view, so `fhirpath/tests/sql_on_fhir.rs` has just enough of one, until the table maker replaces it. All 139 that are about paths pass. Its list `VIEWS` names the 5 others, which are about the view, such as a union of different columns.

## Fuzzing

A fuzzer mutates the test files into new texts, and keeps those that reach new code.
`fuzz/fuzz_targets/round_trip.rs` checks for each text that:

- `parse` never panics, and takes at most 10 seconds.
- A text that parses is written as the same JSON, which parses to the same tree.
- Reading its values, `validate` and `validate_with` never panic.

`fuzz/fuzz_targets/fhirpath.rs` does it with the paths of `fhirpath/tests/cases.txt`: none may panic, and each decimal it computes must be one of JSON.

CI does this for half an hour every night, and 5 minutes for paths. To run it here:

```sh
dotnet run tests/fuzz.cs                  # For an hour; Ctrl+C stops it sooner
dotnet run tests/fuzz.cs -- 5             # For 5 minutes
dotnet run tests/fuzz.cs -- path/to/file  # Only this text, such as a finding
dotnet run tests/fuzz.cs -- 5 fhirpath    # FHIRPath instead, also with a file
```

It works the same on Windows and Linux. Besides .NET 10, it needs this once:

```sh
rustup toolchain install nightly --profile minimal
cargo install cargo-fuzz
```

On Windows it also needs the C++ AddressSanitizer, a component of the Visual Studio Installer.

- **Inputs:** `fuzz/corpus/round_trip`, or `fhirpath`, keeps each text that reached new code. The next run goes on from them.
- **Findings:** the run stops at the first, saves its text in `fuzz/artifacts` and prints `FOUND` with its path. Make it a case first, then fix it.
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
