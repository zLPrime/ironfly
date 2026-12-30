# Proofs of concept

```rust
#[path = "../../anonymizer/src/walk.rs"] // Ironfly can't list every element with its path.
mod walk;
```

This looks like something to clean up, but it stays. Two programs that need the same file show that the library lacks something.

- **Only functionality counts here:** what a program reports or writes must be right. How its code is shared or structured doesn't matter.
- **A workaround is a result.** Code that makes up for a missing feature, or a file included from another proof of concept by path, is a symptom of what Ironfly could offer.
- **Keep it, and propose the feature** in [api-requests.md](../docs/api-requests.md), with the code of the workaround. Don't hide it behind a shared crate or a helper.
- **A bug caused by a workaround** is fixed in the workaround, and named in the request: it is the best reason for the feature.
- **In a review,** a workaround is only a finding if its request is missing.
- **Each has a README in its folder:** what it does and how it is tested. `docs/spec.md` and `docs/test-stand.md` are only about the library.
- **What only a proof of concept needs stays in `poc/`.** `hl7.cs` starts the HL7 validator with the code of `tests/run-validator.cs`, but keeps the warnings, which only it needs.
  Outside `poc/`, only register it, such as in `Cargo.toml`, `report.cs` or CI.
- **A gap in the main test stand is said out loud:** tell the user what it misses, with an example, and propose a change of its own. Never fix it as a side effect.

[The plan](../docs/plan.md#phase-7-proofs-of-concept) has the goals and stages.
