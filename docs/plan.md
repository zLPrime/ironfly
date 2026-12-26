# Plan

**Now:** stage 22 is next. The proposal [Enums for codes](#enums-for-codes) waits for a decision.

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

Programs that use Ironfly for a whole job, to test its API and request improvements. They are checked by the end-to-end tests of existing software.
Each is a crate of its own in `poc/`, such as `poc/anonymizer/`, so `ironfly` keeps its only dependency. Stages 22 and 23 go there too. Their tests are downloaded, pinned and hashed, not committed.

**Interactive:** each has a local web page, such as at `http://127.0.0.1:8080`. Change a rule or the input, and the result changes:

```text
Rules                         Input                       Ironfly           Microsoft
nodesByType('HumanName')      "name": [{                  "name": [{        "name": [{
  redact                        "family": "Chalmers" }]     ...               ...
```

- **More front-ends later:** the job is a library that takes text and gives text, without files, network or processes. The command line and the web page only call it.
  So a console interface, or a page that runs Ironfly itself as WebAssembly, needs no change to it. Neither is built in this phase.
- **Only this computer:** the page listens on `127.0.0.1`, refuses requests from other sites, and loads nothing from the Internet, because the input may be real patient data.

**Compare with other software:** a text file lists the tools, each with its command, so a new one needs no Rust code.

- **On the page:** the first tool's result is beside Ironfly's, with every difference.
- **In the test stand:** one command runs every test through Ironfly and each tool, and prints a table of what passes, what differs and how long it took.
  A difference is settled, as with Firely and the validator.

**Ironfly's API stays as it is.** What a proof of concept misses goes under [API requests](#api-requests), also if there is a way around it. Whether Ironfly gets it is decided later. So a stage ends in one of two ways:

- **It works** with the API as it is, and meets its "Done when".
- **It is hard to build without a change:** then it stops. Its result is its description, and the requests that explain what is missing.

- [x] **21. Anonymizer.** A library and a command-line tool that remove personal data by [rules](spec.md#anonymizer), such as `nodesByType('HumanName')` with `redact`, like [Microsoft's](https://github.com/microsoft/Tools-for-Health-Data-Anonymization), which uses Firely.
  Done when what it can't follow is an error, and every test of that tool passes that has valid R4 and needs no `cryptoHash`.
- [x] **21a. Hashing.** The method `cryptoHash`, as [specified](spec.md#hashing), also in references. It adds the crate `sha2`, only to the anonymizer.
  Done when HMAC gives the values of [RFC 4231](https://www.rfc-editor.org/rfc/rfc4231#section-4), and every row of the spec's table has a test.
- [x] **21b. Comparison with Microsoft's tool.** `dotnet run poc/anonymizer/tests/compare.cs`, [described](test-stand.md#anonymizer), also in CI.
  Done when 26 of its 28 comparisons give the expected JSON, its 4 error tests give an error, and every other difference is settled. The inputs of the other two aren't valid R4, so `parse` must reject them.
- [x] **21c. Page.** A [local web page](spec.md#web-page) to try rules on, beside Microsoft's tool. The later proofs of concept use it too.
  Done when a browser shows both tools on its example, with the same hashes.
- [ ] **22. Table maker.** A command-line tool that turns resources into rows, as a [SQL on FHIR](https://github.com/FHIR/sql-on-fhir.js) view describes.
  It needs the FHIRPath subset under [Later](#later), which is a phase of its own, so that is built first and not in this stage. Views with only plain paths, such as `name.family`, don't need it.
  Compared live with one other tool, chosen at the start of the stage, such as [Helios](https://github.com/HeliosSoftware/hfs) or the reference implementation in Docker.
  The test stand also reads the [test reports](https://github.com/FHIR/sql-on-fhir.js/blob/main/test_report/public/implementations.json) that other implementations publish, and writes ours in the same format.
  Done when every R4 test of SQL on FHIR passes, and the page and the test stand compare.
- [ ] **23. Research pipeline.** The anonymizer, then the table maker: patient data in, anonymous tables out. It needs stages 21b and 22, both working.
  No existing tests cover both, so we write the expected tables. The page shows each step: patient data, anonymous data, tables.
  Compared with Microsoft's tool followed by the one of stage 22.
  Done when Synthea's sample data gives the expected tables, and:
  - **Links survive:** a patient's id and every reference to that patient get matching hashes, so the tables can be joined.
  - **Dates stay useful:** all dates of one patient move by the same number of days.
  - **Nothing leaks:** no table has a name, address or identifier from the input.
  - **Size is no problem:** all 557 Bundles go through, within a time and memory target agreed at the start of the stage.

### API requests

What the proofs of concept miss in Ironfly's API. None is agreed on: each is decided later.

**The anonymizer stops here, at the first one.** It works, but only with `remove_value` and `walk`, which were added to `src/` for it before anybody agreed to them. A trial without them showed that `walk` can be replaced, but `remove_value` is hard to.
Decide on both before the anonymizer is merged: Ironfly keeps them, or they go and the anonymizer gets the workaround or waits.

- [ ] **Remove a value, but not its metadata: hard without.**

  ```rust
  patient.remove_value("birthDate")?;   // "birthDate": "1974-12-25", "_birthDate": {"id": "a"}   ->   "_birthDate": {"id": "a"}
  ```

  For `redact`, when an earlier rule keeps an extension on the value, such as the time of birth on a `birthDate`. `remove` takes both, and `set` with an `Object` keeps the value.
  - **Taking the metadata out and putting it back doesn't work:** no call turns an `Element` into an `Input`. If the value is the only one in its parent, `remove` is an `EMPTY_ELEMENT`. An item of a list can't go back to its place, as `add` puts it last.
  - **So the anonymizer must copy what is around the value,** element by element, into an `Object`. That can't hold both a value and its metadata, so the metadata inside is set afterwards.
  - **Tried twice, with the right results,** but in 84 lines, and 17 s instead of 0.2 for 1,500 names with an extension on each. Copying the whole resource once avoids that, but takes 91 lines, repeats R4's rules on empty elements and extensions, and writes text differently that no rule names, such as `<` for `\u003c`.
- [ ] **Every element with its path: awkward without.**

  ```rust
  for (path, element) in patient.walk() { .. }   // name[0].given[1]
  ```

  For each rule: `nodesByType('HumanName')` finds elements at any depth, and `set` and `remove` need their paths. `children()` reaches them all, but doesn't tell whether an element repeats, so whether its path is `name[0]` or `name`.
  - **Without it,** 47 lines ask an empty resource, where `remove("name[0]")` gives `false`, but `remove("birthDate[0]")` an error. It works. With both workarounds, a Bundle of 5,000 Patients takes 2.9 s instead of 1.3.
  - **Less would do:** with only `Element::repeats()`, the caller's own walk is short.
- [ ] **Whether R4 has a type: awkward without.**

  ```rust
  Element::is_type_name("date")   // true, but false for "Date"
  ```

  To refuse `nodesByType('Date')`, which would match nothing and leave the dates readable.
  - **Without it,** 15 lines in `poc/anonymizer/src/rules.rs` read `meta/r4.txt`, which isn't part of the API. Software outside this repository can't: it needs its own list of R4's types.
- [ ] **A value from JSON text: easy without.**

  ```rust
  patient.set("address[0]", Input::from_json(r#"{"city": "x"}"#)?)?;
  ```

  For the `replaceWith` of `substitute`.
  - **Without it,** 24 lines in `rules.rs` turn a `serde_json::Value` into an `Input`. That loses the last zero of `75.50`, so a decimal needs quotes.
- [ ] **An element's name in JSON: easy without.**

  ```rust
  element.json_name()   // valueQuantity, where name() is value[x]
  ```

  For a rule such as `Observation.valueQuantity`.
  - **Without it,** 7 lines in `path.rs` compare `value` and `type_name()`.

## Later

Each is big enough to be a phase of its own, and is split into stages when it starts. In this order, because each needs the one before.

1. **FHIRPath.** First the subset that SQL on FHIR needs, then the rest.
   When it is there, the anonymizer uses it instead of its own `path.rs`, and for the cases of `generalize`, such as `$this>=0 and $this<20`.
   Only `nodesByType('Address')` stays in the anonymizer, as it is Microsoft's own function and not FHIRPath.
   Done when `path.rs` is gone or holds only that, and the comparison with Microsoft's tool gives the same results as before.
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
