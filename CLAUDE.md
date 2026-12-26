# Ironfly

A FHIR R4 JSON parser and resource model in Rust.

- [docs/plan.md](docs/plan.md): stages and progress. Read it first; update it when a step is done.
- [docs/spec.md](docs/spec.md): what to build.
- [docs/test-stand.md](docs/test-stand.md): how it is tested.
- [docs/optimizations.md](docs/optimizations.md): what could be faster or smaller, for later.
- [docs/api-requests.md](docs/api-requests.md): what programs miss in the API, to be decided.
- `docs/originals/`: history. The files above replace it.

## Code

- One purpose per change, under 200 lines excluding test files.
- Write the least code that passes the tests. No abstraction before its second use.
- No resource names in `src/`. They belong in `meta/r4.txt`.
- Ask before adding a dependency.
- Never panic on input. Never silently drop or fix it.
- When you see room for optimization during feature work, note it in `docs/optimizations.md` instead of doing it.

## Comments and docs

- Comment only to explain why, such as an odd FHIR rule.
- Concrete and short. Show an example first, then explain.
- Commit messages are one short line. Add a body only if the reason isn't obvious.
- No new documents without asking. The README stays under 100 lines.

## Tests

- Write the failing test file first.
- Change an expected result only with a link to the FHIR specification.
- Before calling work done, run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`.

## Stages

- Start each stage of the plan in a new session, so it has a fresh context. What it needs to know is in the documents, not in an old conversation.
- Pieces within a stage, research and reviews go to subagents, not sessions.
- Stages of one feature can run side by side once the API they share is committed. Each has its own session, worktree and branch, and one session merges them.
- One result per stage, such as "the library passes 26 comparisons". Split a stage that has two.
- Stop at half of the context, even in the middle of a stage: finish the step, commit, write what is left in the plan, and end. A fresh session goes on from there.
- Research other software in a subagent. What it finds goes into the spec, so nobody reads that source again.
- Search first, then read the function you need, not the whole file. `docs/spec.md` has the public API.
- A proof of concept in `poc/` tests Ironfly's API and requests improvements in `docs/api-requests.md`, but never changes it.
  It works around what is missing, or does less and documents the gap. If too little is left, it ends as a description with feature requests.

## Commits

- Use a new branch for each feature, from the latest remote `main`.
- Commit to it after each finished step in the plan, without asking.
- Ask before pushing.
- One pull request per finished feature, such as the whole anonymizer, however large. None for a part of one.
- Once the branch is merged into remote `main`, delete the local one.

## Conflicts

The FHIR specification wins, then our documents, then Firely and the HL7 validator. If our documents conflict, ask.
