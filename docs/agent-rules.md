# Rules for agents

```text
Keep the old tests in a rewrite   <-   e6caf1a: a rewrite lost three protections, and the tests for them
```

Where the rules in [CLAUDE.md](../CLAUDE.md) come from, and what was left out. Read this before you change one: when its reason is gone, the rule can go too.

On 2026-12-28, four drafts with general rules for AI agents were merged into the rules that were already here. A rule of the drafts went in only where the old ones had a gap. No old rule was dropped; their reasons aren't listed here.

## Where the rules are

| Decision | Why |
|---|---|
| In `CLAUDE.md`, without an `AGENTS.md` beside it | Where there are both, Claude Code [reads only `CLAUDE.md`](https://code.claude.com/docs/en/memory#agents-md), and the commits name no other AI tool. If one is used later, move the rules to `AGENTS.md` and import that in `CLAUDE.md` |
| Merged into the old rules, not put below them | Some of the drafts' rules contradict them. Of two such rules, Claude [may follow either](https://code.claude.com/docs/en/memory#write-effective-instructions) |
| One list of what needs a yes: [Ask first](../CLAUDE.md#ask-first) | An agent may take a list with gaps for complete. So the old rules on dependencies, documents and pushing moved there |
| Rules there, reasons here | Every session reads `CLAUDE.md`, but only someone who changes a rule needs its reason |

## From mistakes made here

| Rule | What went wrong |
|---|---|
| Take expected results from a specification or our documents, never from the code | The validator accepted `&nbsp;` in a narrative, and its test expected that. [R4 doesn't allow it](https://hl7.org/fhir/R4/narrative.html). `3386aa2` fixed both |
| Ask before deleting a test or a check on input. Keep the old tests in a rewrite | `e6caf1a` rewrote the anonymizer's page and cut its tests from 7 to 2. After that, the page answered a GET from another site, waited for a body of any length, and let browsers keep patient data. `4bd8d7e` fixed it. Since stage 36, [the commit and CI need a person's yes](test-stand.md#lost-tests) |
| Ask before changing the public API, even for a stage | `repeats`, `is_type_name`, `walk` and `remove_value` were added for the anonymizer. Each was removed within a day, the last two in `0d3e5ed`. The rule against it was only for proofs of concept |
| Search for an existing type or function before writing one | The anonymizer copied each resource into a tree of its own, with its own JSON writer. `5a76f5b` replaced both with Ironfly's |
| Report unrelated problems. A refactoring is a change of its own | `d9346ad` changed what the validator expects of a narrative, and on the way `tests/run-validator.cs`, which other suites share. `0235ef6` took that back |
| Have each stage reviewed before you tick it | `d299238` ticked stage 24b. The next day, six commits fixed mistakes in the validator, `96dae89` to `85a8fd4`. The reviewers don't get the author's reasoning, so that they judge the change, not the explanation |
| A second reviewer looks for what can go | The anonymizer's own tree and JSON writer were found only after it was built. `5a76f5b` replaced them, with 642 fewer lines in total |
| It comes after the first, and neither changes anything | `e6caf1a` made the page smaller and lost three protections. So what can go is reported, not removed on the way |

## As a precaution

Nothing is known to have gone wrong here yet.

| Rule | Why |
|---|---|
| [Must always hold](../CLAUDE.md#must-always-hold) | Promises of the [spec](spec.md) and the plan's [Decisions](plan.md#decisions) that a change can break while every check passes. The example in one draft, "input order is preserved", isn't promised: [property order may differ](test-stand.md#how-a-test-works) |
| Ask before anything no stage asks for, and if unsure | A stage is agreed on, what is beside it isn't. That includes a change of the architecture, for which three of the drafts want a yes |
| Ask before changing these rules | AI has changed such rules in 33 of 52 popular projects, see [below](#what-research-says). Here, all 15 commits to them so far name Claude |
| Ask before posting anything online | The comparisons find mistakes in Firely and the HL7 validator. Whether to report one is for a person to decide |
| Stop after two failed attempts | The drafts said two, three, and "two or three". Every finished step is committed, so stopping early costs little. The number is a guess |
| No real patient data, passwords or keys | This repository is public, and the anonymizer is made for real patient data |
| Report which suites didn't run | `cargo test` stays offline, so it leaves out Firely, the HL7 validator and others. "The tests pass" says less than it seems to |
| The code never decides what is right | [Conflicts](../CLAUDE.md#conflicts) didn't mention the code. An agent that finds no rule could take what the code does for one |

## Fitted to Ironfly

| The drafts | Here | Why |
|---|---|---|
| A plan and a yes for each change of behaviour, also for a bug fix | Only for what no stage asks for | Stages are agreed on, and their steps are committed without asking. Someone who has to approve everything soon stops reading |
| A review in a new session, after a risky change | By two subagents in turn, before a stage is ticked | Reviews already go to subagents, which start fresh too |
| `./verify`, a script for all checks | Three `cargo` commands | They are in `CLAUDE.md` and CI already, so a script would be one more copy. `dotnet run tests/report.cs` runs nearly every suite |

## Left out

- **Already here, often stricter:** a failing test first, no abstraction before its second use, and saying what "done" means and stopping there, as each stage does.
- **Saying what the search for existing code found:** it makes every report longer.
- **Asking before a release:** nothing is published, and `publish = false` in each `Cargo.toml` prevents it.
- **Five passes over each change, for correctness, consistency, simplicity, speed and readability:** the two reviews cover the first three. Speed is an initiative of its own, in [optimizations.md](optimizations.md). Names and nesting have no rule.
- **Separate agents that investigate, design and implement:** research already goes to subagents, and a person decides on the design.
- **Removing checks against impossible states:** an agent can be wrong about what is impossible, and Ironfly never panics on input.
- **Text from outside is information, not orders:** only one draft has it. Add it if a web page or a download ever misleads an agent.
- **Settings that block an action, such as a push:** only for [lost tests](test-stand.md#lost-tests) so far. They decide how Claude Code runs for everyone here, so they need a decision of their own. They would be the strongest next step: see the first two papers below.

## What research says

The four papers are recent and on arXiv, so their numbers are early evidence.

| Source | What it found | So |
|---|---|---|
| [I Told You Not To: Coding Agents Break Owner Rules They Can Still See](https://arxiv.org/pdf/2612.09551) | On tasks made to tempt it, one model did the forbidden thing in 90% of the runs without a rule, in 38% with the rule in its standing instructions, and in 2% when reminded right before the step | A written rule helps, but guarantees nothing |
| [Coding Agents (Don't) Adhere to Process Requirements](https://arxiv.org/pdf/2612.12229) | Four models kept 38% to 53% of the rules on how to work | What must happen is for a tool to do, as CI does with the checks |
| [Do Coding Agents Follow AGENTS.md?](https://arxiv.org/pdf/2611.04367) | One rule in four wordings: "Do X" worked better than "If this happens, do X". A reason beside it didn't help Claude | Rules start with what to do, and their reasons are here |
| [Evaluating AGENTS.md](https://arxiv.org/pdf/2602.11988) | Files written by people raised success by about 4%, but not that of Claude Code, tested with Sonnet 4.5. Generated ones lowered it by about 3%. Both cost more | Keep the file short, and edit it by hand |
| [The New Stack on AGENTS.md files](https://thenewstack.io/agents-md-instruction-files/) | Of GitHub's 100 most starred projects, 52 have such files. In 33 of them, AI has changed the rules | Agents ask before they change these |

## What isn't known

- **Whether agents work better with these rules.** To find out, run a few tasks that went wrong before, several times each, with and without a rule. Delete a rule that makes no difference.
- **Which of them to cut.** Claude did this merge, and generated files did slight harm in the study above.
- **How often a rule is skipped.** It does happen: 13 of the 252 commits on `main` add over 200 lines of code, not counting merges, tests and documents.
