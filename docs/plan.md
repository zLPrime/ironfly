# Plan

**Now:** the table maker is done, stages 22 to 22b. The [API requests](api-requests.md) of the proofs of concept wait for a decision. The proposal [Enums for codes](#enums-for-codes) waits for a decision.

When a stage starts, list its steps under it. When it ends, tick it and delete the steps.
Each stage changes the spec first if needed, then the tests, then the code.
It ends when every disagreement with Firely or the validator is settled against the specification.

## Phase 1: Patient and Observation

- [x] **1. Tests first.** Git, crate, lints, test files, runner.
  Done when `cargo test` reads every case and all are `todo`.
- [x] **2. Firely check.** A small .NET program that round-trips the test files.
  Done when every disagreement is settled against the specification.
- [x] **3. Patient.** Metadata, model, parser, writer for ordinary elements.
  Done when the basic Patient, array and decimal cases pass.
- [x] **4. Observation.** Choice elements and nested components.
  Done when the Observation and choice cases pass.
- [x] **5. Extensions.** Extensions and primitive metadata.
  Done when no case is `todo`, including the official examples.
- [x] **6. Finish.** README, CI, HL7 validator (needs Java).
  Done when CI passes and the validator's findings are settled.

## Phase 2: Structure

Any R4 resource, alone or nested, every structural error at once, and every value readable from code.
Enough for a gateway that checks R4 structure, and a pipeline that extracts values in code.

- [x] **7. All of R4.** Metadata generated from the official definitions.
  Done when every official R4 JSON example round-trips, and Firely agrees.
- [x] **8. Nested resources.** `contained`, `Bundle.entry.resource` and the like, typed by their own `resourceType`. Paths get indexes.
  Done when official and Synthea Bundles parse with nothing left raw, and an error inside one names its entry, such as `Bundle.entry[3].resource.birthDate`.
- [x] **9. All errors.** Every error in one run, with no partial resource.
  Done when each error file reports exactly its expected errors, including files with several.
- [x] **10. Read access.** Typed values, choices, extensions by URL, exact decimals. The team reviews the API before it is built.
  Done when usage tests for gateway and pipeline jobs pass, and Firely extracts the same values from every official example.

## Phase 3: Hardening

Proof that phase 2 holds up on real data and hostile input. Stages 11 to 14 can run side by side; 15 comes last.

- [x] **11. Test suites from the Internet.** HL7 fhir-test-cases (format, Bundle and structural cases), Synthea, and mutations of valid files.
  Done when every file passes or is settled, through Ironfly, Firely and the validator.
- [x] **12. Rules of the specification.** An audit of the R4 pages on JSON, datatypes, resources, elements, extensions and Bundle.
  Done when each rule there has a case in `cases.txt` that names it.
- [x] **13. Fuzzing and limits.** Fuzz the parser and the round-trip. Set limits on size, depth and element count.
  Done when CI fuzzes nightly, and every limit has a case.
- [x] **14. Speed.** Benchmarks for single requests, large Bundles and NDJSON.
  Done when the targets agreed at the start of the stage are met, and CI reports a slowdown.
- [x] **15. Wrap-up.** API docs, a CI build with the Rust version the README names, one report of every suite.
  Done when every public item is documented and one command reports every suite. Nothing is published or promised.

## Phase 4: Creating, editing and typed classes

- [x] **16. Creating and editing.** Create a resource in code, or change a parsed one, with the checks `parse` makes. The team reviews the API before it is built.
  Done when usage tests for creating and editing pass, and Firely accepts the resources they write.
- [x] **17. Typed classes.** `observation.status()`, checked by the compiler, in a separate optional crate generated from `r4.txt`. The team reviews the API before it is built.
  Each class only wraps the generic `Resource` or `Element`, so both ways work on the same data. Codes stay text: enums need the code lists of stage 19.
  Done when every R4 type that isn't abstract has a class, the usage tests for reading and editing also pass with classes, and none hides a primitive's extensions or skips a `null`.

## Phase 5: Base R4 validation

Checks that need only the official R4 definitions, run by `validate`: no FHIRPath, no terminology server.

- [x] **18. Required elements.** A `validate` step, separate from `parse`, reports each element below its minimum in the R4 definitions, such as `SampledData.origin` (1..1). It uses the minimums `r4.txt` already holds.
  Done when each kind of missing element has a case, and Firely and the validator agree, so the findings settled as "required elements are validation" go.
- [x] **19. Reference targets and R4's own codes.** The generator adds to `r4.txt` what each `Reference` may point to, such as `Reference(Patient | Group)`, and the codes of each required binding whose code list R4 defines in full, such as `administrative-gender`.
  `validate` reports `"reference": "Medication/1"` where only Patient or Group is allowed, when `reference` or `type` tells the type, and `"gender": "M"`.
  Done when each kind of reference and each such binding has a case, and every difference with Firely and the validator is settled.

## Phase 6: Terminology

Codes that R4 doesn't list, such as those of LOINC and SNOMED CT, checked by a terminology server the user chooses.

- [x] **20. Terminology.** An interface the user implements, such as with tx.fhir.org or Ontoserver. `validate_with` asks it about each code that `validate` can't check. The team reviews the API before it is built.
  Done when each kind of question and answer has a case, `cargo test` stays offline, and every difference with the validator on the official examples, both using tx.fhir.org, is settled.

## Phase 7: Proofs of concept

Programs that use Ironfly for a whole job, to test its API and request improvements. Each has a section below, with its stages.

**Ironfly's API stays as it is.** What a proof of concept misses goes into [api-requests.md](api-requests.md), also if there is a way around it. Whether Ironfly gets it is decided later. So a proof of concept ends in one of two ways:

- **It works** with the API as it is. It works around what is missing, or if that is too complicated, does less and documents the gap.
- **Too little would be left:** then it stops. Its result is its description, and the requests that explain what is missing.

**A crate of its own** in `poc/`, so `ironfly` keeps its only dependency. The job is a library that takes text and gives text, without files, network or processes. The command line and the [website](#phase-9-website) only call it.
So more front-ends can come later, such as a console interface, or a page that runs Ironfly itself as WebAssembly. Neither is built in this phase.

**Interactive:** each has a page on the website. Change the input, and the result changes.
By default it listens on `127.0.0.1`. It refuses requests from other sites, and loads nothing from the Internet, because the input may be real patient data.

**Compared with other software:** in the test stand, a text file lists the tools, each with its command, so a new one needs no Rust code. If that software has end-to-end tests, they are used too: downloaded, pinned and hashed, not committed.

- **On the page:** another tool's result is beside Ironfly's, with every difference.
- **In the test stand:** one command runs every test through Ironfly and each tool, and prints a table of what passes, what differs and how long it took.
  A difference is settled, as with Firely and the validator.

### Anonymizer

- [x] **21. Anonymizer.** A library and a command-line tool that remove personal data by [rules](../poc/anonymizer/README.md), such as `nodesByType('HumanName')` with `redact`, like [Microsoft's](https://github.com/microsoft/Tools-for-Health-Data-Anonymization), which uses Firely.
  Done when what it can't follow is an error, and every test of that tool passes that has valid R4 and needs no `cryptoHash`.
- [x] **21a. Hashing.** The method `cryptoHash`, as [specified](../poc/anonymizer/README.md#hashing), also in references. It adds the crate `sha2`, only to the anonymizer.
  Done when HMAC gives the values of [RFC 4231](https://www.rfc-editor.org/rfc/rfc4231#section-4), and every row of its table has a test.
- [x] **21b. Comparison with Microsoft's tool.** `dotnet run poc/anonymizer/tests/compare.cs`, [described](../poc/anonymizer/README.md#tests), also in CI.
  Done when 26 of its 28 comparisons give the expected JSON, its 4 error tests give an error, and every other difference is settled. The inputs of the other two aren't valid R4, so `parse` must reject them.
- [x] **21c. Page.** A page to try rules on, beside Microsoft's tool. The [website](#phase-9-website) has it.
  Done when a browser shows both tools on its example, with the same hashes.

**Without what Ironfly's API misses:** it finds the paths of elements [itself](api-requests.md#every-element-with-its-path), and [can't remove a value but keep the extension on it](api-requests.md#remove-a-value-but-not-its-metadata), so that is an error.

### Table maker

- [x] **22. Table maker.** A library and a command-line tool that turn resources into [rows](../poc/table-maker/README.md), as a [SQL on FHIR](https://github.com/FHIR/sql-on-fhir.js) view describes.
  It uses the FHIRPath of [phase 8](#phase-8-fhirpath-for-the-table-maker), and adds `getResourceKey()` and `getReferenceKey(Patient)`.
  Done when every R4 test of SQL on FHIR passes: 144 in the pinned version.
- [x] **22a. Comparison with another tool.** `dotnet run poc/table-maker/tests/compare.cs`, [described](../poc/table-maker/README.md#tests), also in CI. The tool is the reference implementation, `sof-js`, in Docker.
  It also reads the [test reports](https://github.com/FHIR/sql-on-fhir.js/blob/main/test_report/public/implementations.json) that other implementations publish, and writes ours in the same format.
  Done when one command prints what passes in each, and every difference is settled.
- [x] **22b. Page.** A page on the [website](#phase-9-website) to try a view on, with the result of the tool of 22a beside Ironfly's.
  Done when a browser shows both on its example, with every difference.

### Research pipeline

- [ ] **23. Research pipeline.** The anonymizer, then the table maker: patient data in, anonymous tables out. It needs stages 21b and 22a, both working, and the page needs 22b.
  No existing tests cover both, so we write the expected tables. The page shows each step: patient data, anonymous data, tables.
  Compared with Microsoft's tool followed by the one of stage 22a.
  Done when Synthea's sample data gives the expected tables, and:
  - **Links survive:** a patient's id and every reference to that patient get matching hashes, so the tables can be joined.
  - **Dates stay useful:** all dates of one patient move by the same number of days.
  - **Nothing leaks:** no table has a name, address or identifier from the input.
  - **Size is no problem:** all 557 Bundles go through, within a time and memory target agreed at the start of the stage.

### Validator

- [x] **24. Validator.** A library and a command-line tool that report everything Ironfly can tell about a resource, as an R4 `OperationOutcome`, like the [HL7 validator](https://github.com/hapifhir/org.hl7.fhir.core).
  Beside what `parse` and `validate` report, it checks R4's [own rules](../poc/validator/README.md#rules), such as `per-1`, follows references inside a resource or Bundle, and names the line of each issue.
  Done when each rule it knows has a case, and it names the rules of a resource that it doesn't check.
- [x] **24a. Terminology server.** The option `-tx https://tx.fhir.org/r4`, as in the HL7 validator, for codes R4 doesn't list.
  Done when the codes of the official examples get the answers that `tests/terminology.cs` got, and `cargo test` stays offline.
- [x] **24b. Comparison with the HL7 validator.** `dotnet run poc/validator/tests/compare.cs`, also in CI.
  Done when both find the same in our cases, the official examples and HL7's test cases, or the difference is settled.
- [x] **24c. Page.** A page like the anonymizer's, for one resource: each issue at its line, beside those of the HL7 validator.
  Done when a browser shows both on its example.

**Not in it:** profiles, such as US Core, and the rules that need [FHIRPath](#later). They come with those phases.

## Phase 8: FHIRPath for the table maker

```rust
let path = Path::new("name.where(use = 'official').first().family")?;   // Err: what it can't read or doesn't support
path.evaluate(&patient)?                                                // Chalmers. Err: such as `name.given and true` with two `given`
```

The [API](spec.md#fhirpath). Only the part of [FHIRPath](https://hl7.org/fhirpath/) that SQL on FHIR needs: what it [requires](https://github.com/HL7/sql-on-fhir/blob/main/input/pagecontent/StructureDefinition-ShareableViewDefinition-notes.md), and what its tests also use.

| Part | Stage |
|---|---|
| `name.given`, `Patient.name`, `name[0]`, `$this`, `%constant`, parentheses, `'text'`, `true` | 25 |
| `where`, `exists`, `empty`, `first`, `ofType`, `extension`, `not`, `join` | 25 |
| `and`, `or`, and `=` and `!=` of text and booleans | 25 |
| `1`, `0.5`, `-1`, `+ - * /`, `< <= > >=`, and `=` and `!=` of numbers, dates and times | 26 |
| `lowBoundary`, `highBoundary` | 28 |

- **A crate of its own,** `ironfly-fhirpath` in `fhirpath/`, like `ironfly-typed`. The table maker uses it, later the anonymizer and the validator too.
  It uses only the public API of `ironfly`, which stays as it is. It compares dates itself, and reads from `meta/r4.txt` what the API doesn't tell, such as that an `Age` is a `Quantity`.
- **Anything else is an error** of `Path::new`, such as `name.trace('x')`: never an empty result.
- **`getResourceKey()` and `getReferenceKey(Patient)`** are SQL on FHIR's own, not FHIRPath. So the table maker has to be able to add functions. The anonymizer needs the same for `nodesByType`.

- [x] **25. Paths.** Reads a path and finds elements with it. The team reviews the API before it is built: what a result is, how constants and functions are added, and whether a name R4 doesn't have, such as `nmae`, is an error.
  `dotnet run tests/sql-on-fhir.cs` runs the paths of SQL on FHIR's tests, [described](test-stand.md#fhirpath).
  Done when each part of stage 25 has a case, also with no element and with several, and every path of SQL on FHIR's tests that needs only these parts gives the expected values.
- [x] **26. Numbers and dates.** Calculates and compares: `value.ofType(Range).low.value + 1`. Decimals are exact: `0.1 + 0.2 = 0.3`.
  `2012 < 2012-03` is empty, as it depends on the month. `1 / 3` is [rounded](spec.md#what-it-supports), nothing else is.
  Done when each operator has a case for each type it takes, and no number or date panics, also when fuzzed.
- [x] **27. Comparison with HL7's tests and Firely.** `dotnet run tests/fhirpath.cs`, also in CI, [described](test-stand.md#fhirpath). Of HL7's 1,761 FHIRPath tests for R4, 256 passed then, 1,500 were refused and 5 were settled.
  Done when each that needs only stages 25 and 26 passes, none of the others gives a wrong result instead of an error, Firely finds the same on the official examples, and every difference is settled.
- [x] **28. Boundaries.** The earliest and latest a value can mean: `1970-06` is `1970-06-01` to `1970-06-30`, and `1.0` is `0.95` to `1.05`. They aren't in the normative FHIRPath yet, but 8 tests of SQL on FHIR use them.
  Done when those 8 pass, and the about 60 of HL7's tests for them pass or are settled.

## Phase 9: Website

One website for the proofs of concept, which can be hosted, instead of a page and a server for each:

```text
browser ── web (Rust, axum) ─┬─ Ironfly, in the same process
                             ├─ hl7        Java: validator_cli.jar server
                             └─ microsoft  .NET: ASP.NET around Microsoft's library
```

**It looks and behaves like the two local pages of phase 7.** Ask before changing that.

It replaces them, so two things change:

- **Not only for this computer:** by default it still is, but it can be hosted. Then it says not to enter real patient data.
- **Other tools are services that stay running,** instead of commands in `tools.txt`. The test stand keeps the commands.

- [x] **30. Services.** The HL7 validator's server mode, and Microsoft's anonymizer in ASP.NET, each with a Dockerfile, in `poc/web/`.
  Done when both give the same results as their command lines on the inputs of `cases.txt` and Microsoft's own tests, and leave no input on disk.
- [x] **31. Website.** `ironfly-web` with both pages, a bar to switch between them, and the addresses `/anonymizer` and `/validator`. It adds `axum`, `tokio`, `tower-http` and `reqwest`, only to this crate. It replaces the pages of phase 7 and their servers, and has their tests.
  `POST /api/hl7` forwards the text unchanged to the address that a setting gives for `hl7`, so a new tool needs no Rust code.
  - **HL7:** `POST :3000/validateResource?assumeValidRestReferences=true&allowExampleUrls=true&extension=http://example.org&validationTimeout=25000`.
    The options of `tests/run-validator.cs` only count in the address. After those 25 s, a warning says that issues may be missing. Without a limit, a Bundle of 5 MB can block it for minutes.
    It checks one resource at a time, also one whose visitor has left. Its container isn't reachable from outside, only from the other containers.
  - **Microsoft's:** `POST :8080/anonymize` with `{"rules":"…","input":"…"}`, both as text. An error has the status 422 and its messages as text.
  Done when it looks and behaves like the pages of phase 7, apart from the bar, and passes their tests for the protections.
  [Its README](../poc/web/README.md) describes what it does, how to start and host it, and how it is tested.
- [x] **32. Hosting.** `compose.yml` starts everything, and CI builds and tests it.
  Both services run with `read_only: true`, so that nothing can be written, with `restart: unless-stopped`, and with a memory limit: 2 GB for HL7, 1 GB for Microsoft's.
  Done when one command starts the website on a computer that has only Docker, and it passes the same. Where to host it is decided later.
  The pull request is merged with a merge commit, so that `poc/web/tests/pages.cs` and `services.cs`, which were only for building the website, stay in the history.

## Phase 10: Faster HL7 tests

- [x] **33. Faster HL7 tests.** `tests/run-validator.cs` starts the HL7 validator for every suite and for `poc/validator/tests/compare.cs`. It runs offline, except on a first run or with a terminology server. On Windows, its files are opened 32 at once; for the packages, that starts with the second run in a worktree.
  Done when each suite with it reports the same as before, and `validator.cs` and `mutations.cs` take under 2 minutes each on Windows. When its files weren't opened for a day, `mutations.cs` may take 3.
- [x] **34. No script of its own for the comparison.** `poc/validator/tests/compare.cs` starts the HL7 validator with `tests/run-validator.cs`, and keeps its warnings. `poc/validator/tools.txt` is only for other tools.
  Done when `poc/validator/hl7.cs` is gone and `compare.cs` reports the same as before.
- [ ] **35. HL7 validator with the fix for unknown types.** Waits for a release after 7.0.11: offline, 7.0.10 and 7.0.11 crash on a StructureDefinition whose `type` R4 doesn't have, such as `date.id` in `dataelements.json`. The fix is on their `master`: `checkTypeValue` in `InstanceValidator.java` no longer calls `additionalResourceNames.contains(v)`.
  Update the address and hash in `tests/run-validator.cs` and `poc/web/hl7/Dockerfile`, and compare `dataelements.json` again with `compare.cs -- all`.
  Done when every suite that starts the validator has no unsettled or stale differences, and `compare.cs -- all` leaves no example out.

**Not worth a stage: keeping the validator's results** for files that didn't change. It would save about 2 minutes of `tests/report.cs`. `tests/synthea.cs` takes an hour, but only runs again when the jar or its checks change.

## Phase 11: Checks instead of rules

- [ ] **36. Lost tests.** `tests/lost-tests.cs` lists the tests that each commit of a branch deletes, ignores or weakens, and both the commit and CI fail on them until a person agrees: [test-stand.md](test-stand.md#lost-tests).
  GitLab's [playbook](https://handbook.gitlab.com/handbook/engineering/workflow/ai-assisted-development/) compares only the number of tests. In pull request 2 that number rose from 91 to 106 test functions, although `e6caf1a` in it lost three checks. `4bd8d7e` brought them back.
  Done when `dotnet run tests/lost-tests.cs -- e6caf1a^ e6caf1a` lists the tests of all three, CI runs it on pull requests, and Claude Code asks the user before a commit that loses tests.
  Left to a person: create the label, and make the check required on `main`. Until then, a red check doesn't stop a merge.

## Later

Each is big enough to be a phase of its own, and is split into stages when it starts. The first three are in this order, because each needs the one before. The demo only needs [stage 23](#research-pipeline).

1. **The rest of FHIRPath,** after [phase 8](#phase-8-fhirpath-for-the-table-maker).
   When it is there, the anonymizer uses it instead of its own `path.rs`, and for the cases of `generalize`, such as `$this>=0 and $this<20`.
   Only `nodesByType('Address')` stays in the anonymizer, as it is Microsoft's own function and not FHIRPath.
   Done when `path.rs` is gone or holds only that, and the comparison with Microsoft's tool gives the same results as before.
2. **Profile validation.** Needs FHIRPath for invariants and terminology for bindings.
3. **Patch.** FHIR's patch formats, for servers. Uses the edits of stage 16.
4. **Demo in the browser.** One page that shows everything Ironfly does, as WebAssembly, so no data leaves the browser:

   ```text
   FHIR JSON -> validate -> anonymize -> flatten into tables -> SQLite -> query in SQL
   ```

   It is a page for the pipeline of stage 23. The [website](#phase-9-website) stays for comparing with other tools, which need a server.
   - **First a trial,** as nothing was compiled to WebAssembly yet: its size, its speed, and input nested 100 levels deep.
   - **SQLite** is its official WebAssembly build, a new dependency, served with the page. It turns `75.50` into `75.5` in a column of numbers, so the exact text needs a column of text.
   - **Also on the page:** a FHIRPath and what it finds, an edit, and an `.ndjson` file with many resources.
   - **Options, off by default:** the time and memory of each step, and a terminology server, which is the only thing that sends data out. Memory is what Ironfly and SQLite count, without the browser's own.
   - **Predefined examples.** Each fills in everything: the input, the rules, the views and the query. Their data is made up, official or Synthea's, and comes with the page:

     | Example | Shows |
     |---|---|
     | A patient with observations | The whole way. Two tables, joined in SQL after the anonymizer hashed their ids |
     | A patient with several mistakes | All errors at once, each with its line. Nothing goes on to the next step |
     | A Period that ends before it starts, a reference to a wrong type | What is valid JSON of R4, but breaks its rules |
     | Names, addresses and dates in many places | Keep, redact, hash, and move dates |
     | A questionnaire with nested answers | `repeat` and `forEach`: one row for each answer |
     | A weight of `75.50` | A FHIRPath that finds it, an edit that keeps everything else as it was, and a wrong edit that changes nothing |
     | Many patients, as `.ndjson` | Counts and averages in SQL, with time and memory |

   Done when each example gives its expected result in a browser, and the page works without a network.

## Proposals

A proposal ends in a decision, not in code, so it has a name instead of a stage number. If the team chooses to build it, that becomes the next stage. If not, its document stays, and [Decisions](#decisions) says why.
Like a stage, it starts in a new session and lists its steps.

### Enums for codes

Drafts how `patient.gender()` could give `AdministrativeGender::Male` instead of text, from the code lists of stage 19. Nothing is built into `ironfly-typed` yet.

- [x] **API draft:** reading, creating and editing, first for a few elements, such as `Patient.gender` and `Quantity.comparator`.
- [x] **Compile time:** a throwaway prototype that generates an enum for every code list. Compare clean debug and release builds, and a rebuild after a small change, with and without the enums, several times each.
- [x] **`docs/codes.md`:** the possible solutions, their gaps and their tradeoffs, each shown with an example, then the measurements and a recommendation.
  - Solutions: text as now, constants, a wrapper type, an enum with `Other(text)`, a closed enum beside `text()`, and any better one found.
  - Gaps: a code outside the list, such as `"M"`, which `parse` accepts; a code with only an extension; codes that aren't Rust names, such as `<=` and `4.0.1`; value sets that share a name; long lists, such as `spdx-license`; lists R4 leaves open, such as MIME types; codes inside a `CodeableConcept`; code that now passes text, such as `.gender("male")`.

The team decides later, from [codes.md](codes.md). Until then, codes stay text.

## Optimizations

An initiative of its own, after the benchmarks of stage 14: [optimizations.md](optimizations.md). It changes speed and memory, never functionality.

## Decisions

| Decision | Why |
|---|---|
| Metadata is a text file | A new resource needs no Rust code |
| `r4.txt` is generated from the official definitions | R4 has about 145 resources: too many to type by hand |
| `serde_json` with `raw_value` is the only dependency | Keeps decimal text exact |
| Compare JSON after round-trip, not a shared normalized format | FHIR JSON is already neutral, so no adapters are needed |
| Each suite prints its own report; `tests/report.cs` only runs them and prints a line for each | No separate reporting code |
| `cargo test` stays offline; downloaded suites are pinned and hashed, not committed | Thousands of files, checked like the validator |
| A resource or errors, never both | A partial resource would drop input |
| Required elements are checked by `validate`, not `parse` | A pipeline may not want it, and parsing stays apart from validation |
| `validate` doesn't follow a reference, not even to `#m1` | Its text or `type` mostly tells the type, and following them is out of scope |
| `validate_with` takes a function, not a trait | It can ask any server or table. As questions don't depend on the answers, they can be collected and asked in one batch |
| A code nobody could check is an error, `UNCHECKED_CODE` | `Ok` must mean that every code asked about is right. Who accepts local codes skips that category |
| Typed classes wrap the generic tree, in their own crate | One parser, writer and set of checks, no resource names in `src/`, and generic users don't compile them |
| `build.rs` writes the classes from `r4.txt`; they aren't committed | About 130,000 lines, which could fall behind `r4.txt` |
| FHIRPath is a crate of its own | The whole of it has about 110 functions, and other implementations have several times the code of `ironfly`. Who only parses doesn't compile it |
| Structure before FHIRPath, profiles and terminology | A gateway and a pipeline need structure first |
| The library never calls a network | Users choose their terminology server; tests stay offline |
| No publishing, versioning policy or other public commitment | The project is still an experiment |
| No full day of fuzzing | The half hour every night goes on from the inputs before it, and is a day in 48 nights |
| A proof of concept is a library with thin front-ends | The command line and the website need it now, a console or WebAssembly later |
| The first interactive front-end is a website with a server | It can show other tools beside Ironfly, which WebAssembly in a browser can't |
| The anonymizer uses `sha2`, and HMAC is written by hand | HMAC is about 15 lines, checked with the values of RFC 4231, and saves the crate `hmac` |
| HAPI comes later, if needed | Firely and the validator come first |
