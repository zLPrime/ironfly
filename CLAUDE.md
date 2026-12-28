# Ironfly

A FHIR R4 JSON parser and resource model in Rust.

- [docs/plan.md](docs/plan.md): stages and progress. Read it first; update it when a step is done.
- [docs/spec.md](docs/spec.md): what to build.
- [docs/test-stand.md](docs/test-stand.md): how it is tested.
- [docs/optimizations.md](docs/optimizations.md): what could be faster or smaller, for later.
- [docs/api-requests.md](docs/api-requests.md): what programs miss in the API, to be decided.
- [docs/agent-rules.md](docs/agent-rules.md): where the rules below come from. Read it only to change one.
- `docs/originals/`: history. The files above replace it.

## Must always hold

Stop and ask before breaking one of these, even if every check passes.

- Never panic on input. Never silently drop or fix it: `75.50` stays `75.50`.
- `parse` returns a resource, or all its errors with their paths. Never both.
- An edit works in full or changes nothing. `validate` changes nothing.
- The library never calls a network, and `cargo test` stays offline.
- No resource names in `src/`. They belong in `meta/r4.txt`.

## Ask first

Go ahead with what a stage of the plan asks for, a bug fix, or a change in one place that keeps the behaviour.
Ask before anything else, and if unsure. Say what problem it solves, what else is possible, and how to undo it.

Even for a stage, ask before:

- Changing the public API.
- Adding or upgrading a dependency, or adding a document, unless the plan says so.
- Deleting, skipping or loosening a test, a check on input or a CI job, unless the plan says so. Settling a difference with another tool isn't loosening.
- Changing these rules.
- Pushing, merging into remote `main`, posting anything online, or deleting anything outside the task.

Stop after two failed attempts at the same problem. Undo your own changes since the last commit that passed, and report what you tried.

## Code

- One purpose per change, under 200 lines excluding test files. A refactoring is a change of its own.
- Report unrelated problems instead of fixing them along the way.
- Search for an existing type or function before writing one.
- Write the least code that passes the tests. No abstraction before its second use.
- No real patient data, passwords or keys in code, tests, logs or messages. Use the official examples, Synthea's data or made-up values.
- When you see room for optimization during feature work, note it in `docs/optimizations.md` instead of doing it.

## Comments and docs

- Comment only to explain why, such as an odd FHIR rule.
- Concrete and short. Show an example first, then explain.
- Commit messages are one short line. Add a body only if the reason isn't obvious.
- The README stays under 100 lines.

## Tests

- Write the failing test file first.
- Take expected results from a specification or our documents, never from what the code returns.
- Change an expected result only with a link to the FHIR specification.
- Keep the old tests in a rewrite.
- Before calling work done, run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`.
  Then report in plain language what changed, each result, which suites of [docs/test-stand.md](docs/test-stand.md) you didn't run, and what you are unsure about.

## Stages

- Start each stage of the plan in a new session, so it has a fresh context. What it needs to know is in the documents, not in an old conversation.
- Pieces within a stage, research and reviews go to subagents, not sessions.
- Have each stage reviewed before you tick it, by two subagents in turn. Give them the requirement and the change, not your reasoning.
  The first tries to break it: edge cases, wrong assumptions, lost protections. Once that is fixed, the second looks for what can go: duplicates of existing code, needless abstractions, dead code. Neither changes anything.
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
- One pull request per finished feature, such as the whole anonymizer, however large. None for a part of one.
- Once the branch is merged into remote `main`, delete the local one.

## Conflicts

The FHIR specification wins, then our documents, then Firely and the HL7 validator. The code never decides: it shows what Ironfly does, not what it should do.
If our documents conflict, or nothing says what is right, ask.
