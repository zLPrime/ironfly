# Plan

**Now:** stage 21a is next. The proposal [Enums for codes](#enums-for-codes) waits for a decision.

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

Programs that use Ironfly for a whole job, checked by the end-to-end tests of existing software.
Each is a crate of its own, so `ironfly` keeps its only dependency. Their tests are downloaded, pinned and hashed, not committed.

**Interactive:** each has a local web page, such as at `http://127.0.0.1:8080`. Change a rule or the input, and the result changes:

```text
Rules                         Input                       Ironfly, 2 ms     Microsoft, 900 ms
nodesByType('HumanName')      "name": [{                  "name": [{        "name": [{
  redact                        "family": "Chalmers" }]     ...               ...
                                                          Same result
```

- **More front-ends later:** the job is a library that takes text and gives text, without files, network or processes. The command line and the web page only call it.
  So a console interface, or a page that runs Ironfly itself as WebAssembly, needs no change to it. Neither is built in this phase.
- **Only this computer:** the page listens on `127.0.0.1`, refuses requests from other sites, and loads nothing from the Internet, because the input may be real patient data.

**Compare with other software:** a text file lists the tools, each with its command, so a new one needs no Rust code:

```text
# tool    | command
microsoft | Microsoft.Health.Fhir.Anonymizer.R4.CommandLineTool -i {input} -o {output} -c {rules}
```

- **On the page:** choose a tool to see its result beside Ironfly's, with every difference and both times. The page can only name a tool from the file, never send a command.
- **In the test stand:** one command runs every test through Ironfly and each tool, and prints a table of what passes, what differs and how long it took.
  A difference is settled, as with Firely and the validator.
- **A fair time:** a tool that starts anew for each file, as Microsoft's does on .NET, mostly shows its start. So the test stand also times many files in one run.

- [x] **21. Anonymizer.** A library and a command-line tool that remove personal data by rules, such as `nodesByType('HumanName')` with `redact`, like [Microsoft's](https://github.com/microsoft/Tools-for-Health-Data-Anonymization), which uses Firely.
  Done when [the spec](spec.md#anonymizer) describes the rules, every method but `cryptoHash` works, what it can't follow is an error, and 24 of that tool's 38 tests pass: 14 of 28 comparisons, its 4 error tests, and 6 inputs that aren't R4. Of the other 14 comparisons, 12 need `cryptoHash`, and 2 have inputs that aren't valid R4.
- [ ] **21a. Hashing.** The method `cryptoHash`, as [specified](spec.md#hashing), also in references. `cryptoHashKey` is accepted but unused so far: it is needed once a rule hashes.
  It adds one crate, `sha2`, only to the anonymizer. HMAC is written by hand, about 15 lines.
  Done when HMAC gives the values of [RFC 4231](https://www.rfc-editor.org/rfc/rfc4231#section-4), and every row of the spec's table has a test.
- [ ] **21b. Comparison with Microsoft's tool.** `dotnet run tests/anonymizer.cs`, [described](test-stand.md#anonymizer) and running since stage 21, against Microsoft's pinned and hashed [release](https://github.com/microsoft/Tools-for-Health-Data-Anonymization/releases). It needs stage 21a: until then Ironfly refuses the rules for the official examples, so all 730 differ.
  With `redact` in place of `cryptoHash`, the 730 agreed or were settled. Left: run it with hashing, settle what that brings, and see its new CI job pass on Linux.
  Done when 26 of the tool's 28 R4 comparisons give the expected JSON, and its 4 error tests give an error. The inputs of the other two, `patient-generalize.json` and `patient-special-content.json`, aren't valid R4: `parse` must reject them.
  Also when every difference between both tools on the test files is settled.
- [ ] **21c. Page.** A [local web page](spec.md#web-page) to try rules on, beside a tool of `anonymizer/tools.txt`. The later proofs of concept use it too.
  Built and tested: it refuses a wrong `Host` or `Origin`, loads nothing from the Internet, and runs only tools of that file. In a browser, both tools gave the same result on its example, which has no hashes. Left: a rule with `cryptoHash` in that example. It needs stage 21a.
  Done when a browser shows both tools on that example, with the same hashes.
- [ ] **22. Table maker.** A command-line tool that turns resources into rows, as a [SQL on FHIR](https://github.com/FHIR/sql-on-fhir.js) view describes.
  It needs the FHIRPath subset under [Later](#later), so that is built first. Views with only plain paths, such as `name.family`, don't need it.
  Compared live with one other tool, chosen at the start of the stage, such as [Helios](https://github.com/HeliosSoftware/hfs) or the reference implementation in Docker.
  The test stand also reads the [test reports](https://github.com/FHIR/sql-on-fhir.js/blob/main/test_report/public/implementations.json) that other implementations publish, and writes ours in the same format.
  Done when every R4 test of SQL on FHIR passes, and the page and the test stand compare.
- [ ] **23. Research pipeline.** The anonymizer, then the table maker: patient data in, anonymous tables out. It needs stages 21b and 22.
  No existing tests cover both, so we write the expected tables. The page shows each step: patient data, anonymous data, tables.
  Compared with Microsoft's tool followed by the one of stage 22.
  Done when Synthea's sample data gives the expected tables, and:
  - **Links survive:** a patient's id and every reference to that patient get matching hashes, so the tables can be joined.
  - **Dates stay useful:** all dates of one patient move by the same number of days.
  - **Nothing leaks:** no table has a name, address or identifier from the input.
  - **Size is no problem:** all 557 Bundles go through, within a time and memory target agreed at the start of the stage.

## Later

Each is big enough to be a phase of its own, and is split into stages when it starts. In this order, because each needs the one before.

1. **FHIRPath.** First the subset that SQL on FHIR needs, then the rest.
2. **Profile validation.** Needs FHIRPath for invariants and terminology for bindings.
3. **Patch.** FHIR's patch formats, for servers. Uses the edits of stage 16.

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
| Structure before FHIRPath, profiles and terminology | A gateway and a pipeline need structure first |
| The library never calls a network | Users choose their terminology server; tests stay offline |
| No publishing, versioning policy or other public commitment | The project is still an experiment |
| No full day of fuzzing | The half hour every night goes on from the inputs before it, and is a day in 48 nights |
| A proof of concept is a library with thin front-ends | The command line and the web page need it now, a console or WebAssembly later |
| The first interactive front-end is a local web page | It can run other tools beside Ironfly, which WebAssembly in a browser can't |
| The anonymizer uses `sha2`, and HMAC is written by hand | HMAC is about 15 lines, checked with the values of RFC 4231, and saves the crate `hmac` |
| HAPI comes later, if needed | Firely and the validator come first |
