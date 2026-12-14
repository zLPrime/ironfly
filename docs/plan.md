# Plan

**Now:** stage 7.

When a stage starts, list its steps under it. When it ends, tick it and delete the steps.
Each stage changes the spec first if needed, then the tests, then the code.
It ends when every disagreement with Firely or the validator is settled against the specification.
Weeks are for one senior developer.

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

- [ ] **7. All of R4.** Metadata generated from the official definitions. 2–3 weeks.
  Done when every official R4 JSON example round-trips, and Firely agrees.
  1. A generator that writes `r4.txt` from the pinned official definitions. For Patient and Observation, it changes only what the spec explains.
  2. Resources based on `Resource`, not `DomainResource`, such as Bundle, Binary and Parameters.
  3. Elements that reuse another element's definition, such as `Questionnaire.item.item`.
  4. The remaining primitives: `oid`, `uuid`, and `xhtml` as a string.
  5. Every official R4 JSON example, downloaded pinned and hashed, through Ironfly and Firely.
- [ ] **8. Nested resources.** `contained`, `Bundle.entry.resource` and the like, typed by their own `resourceType`. Paths get indexes. 1–2 weeks.
  Done when official and Synthea Bundles parse with nothing left raw, and an error inside one names its entry, such as `Bundle.entry[3].resource.birthDate`.
- [ ] **9. All errors.** Every error in one run, with no partial resource. 1–2 weeks.
  Done when each error file reports exactly its expected errors, including files with several.
- [ ] **10. Read access.** Typed values, choices, extensions by URL, exact decimals. The team reviews the API before it is built. 2–3 weeks.
  Done when usage tests for gateway and pipeline jobs pass, and Firely extracts the same values from every official example.

Stage 10 can start after stage 7, next to stages 8 and 9.

## Phase 3: Hardening

Proof that phase 2 holds up on real data and hostile input. Stages 11 to 14 can run side by side; 15 comes last.

- [ ] **11. Test suites from the Internet.** HL7 fhir-test-cases (format, Bundle and structural cases), Synthea, and mutations of valid files. 2–3 weeks.
  Done when every file passes or is settled, through Ironfly, Firely and the validator.
- [ ] **12. Rules of the specification.** An audit of the R4 pages on JSON, datatypes, resources, elements, extensions and Bundle. 1–2 weeks.
  Done when each rule there has a case in `cases.txt` that names it.
- [ ] **13. Fuzzing and limits.** Fuzz the parser and the round-trip. Set limits on size, depth and element count. 1–2 weeks.
  Done when a day of fuzzing finds nothing, CI fuzzes nightly, and every limit has a case.
- [ ] **14. Speed.** Benchmarks for single requests, large Bundles and NDJSON. 1 week.
  Done when the targets agreed at the start of the stage are met, and CI reports a slowdown.
- [ ] **15. Release.** API docs, versioning policy, oldest supported Rust in CI, one report of every suite. 1 week.
  Done when the crate is ready to publish. Publishing is asked first.

## Phase 4: Later

Planned after phase 3, in this order, because each needs the one before.

1. **Terminology.** An interface the user implements, such as with tx.fhir.org or Ontoserver. Small code systems that R4 defines itself, such as `administrative-gender`, are checked without one.
2. **FHIRPath.** First the subset that SQL on FHIR needs, then the rest.
3. **Profile validation.** Needs FHIRPath for invariants and terminology for bindings.
4. **Writing and patch.** For servers.

## Decisions

| Decision | Why |
|---|---|
| Metadata is a text file | A new resource needs no Rust code |
| `r4.txt` is generated from the official definitions | R4 has about 145 resources: too many to type by hand |
| `serde_json` with `raw_value` is the only dependency | Keeps decimal text exact |
| Compare JSON after round-trip, not a shared normalized format | FHIR JSON is already neutral, so no adapters are needed |
| `cargo test` output is the report | No separate reporting code |
| `cargo test` stays offline; downloaded suites are pinned and hashed, not committed | Thousands of files, checked like the validator |
| A resource or errors, never both | A partial resource would drop input |
| Structure before FHIRPath, profiles and terminology | A gateway and a pipeline need structure first |
| The library never calls a network | Users choose their terminology server; tests stay offline |
| HAPI comes later, if needed | Firely and the validator come first |
