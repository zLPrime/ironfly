# Plan

**Now:** stage 3, step 3.

When a stage starts, list its steps under it. When it ends, tick it and delete the steps.

- [x] **1. Tests first.** Git, crate, lints, test files, runner.
  Done when `cargo test` reads every case and all are `todo`.
- [x] **2. Firely check.** A small .NET program that round-trips the test files.
  Done when every disagreement is settled against the specification.
- [ ] **3. Patient.** Metadata, model, parser, writer for ordinary elements.
  Done when the basic Patient, array and decimal cases pass.
  - [x] 1. JSON reader: bad syntax, duplicate keys, nesting
  - [x] 2. Metadata file and its reader
  - [ ] 3. Model, parser and writer, with Patient's simplest elements
  - [ ] 4. Primitive formats
  - [ ] 5. The rest of Patient's ordinary elements
  - [ ] 6. Observation's ordinary elements
- [ ] **4. Observation.** Choice elements and nested components.
  Done when the Observation and choice cases pass.
- [ ] **5. Extensions.** Extensions and primitive metadata.
  Done when no case is `todo`, including the official examples.
- [ ] **6. Finish.** README, CI, HL7 validator (needs Java).
  Done when CI passes and the validator's findings are settled.

## Decisions

| Decision | Why |
|---|---|
| Metadata is a text file | A new resource needs no Rust code |
| `serde_json` with `raw_value` is the only dependency | Keeps decimal text exact |
| Compare JSON after round-trip, not a shared normalized format | FHIR JSON is already neutral, so no adapters are needed |
| `cargo test` output is the report | No separate reporting code |
| HAPI comes later, if needed | Firely and the validator come first |
