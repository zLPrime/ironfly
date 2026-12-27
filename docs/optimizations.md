# Optimizations

Ways to make Ironfly faster or smaller without changing what it accepts, returns or reports.
They are an initiative of their own, after the benchmarks of stage 14 in [plan.md](plan.md), and never part of feature work.

When you see room for one during feature work, add it here: an example, the change, the gain, and what to watch for.
Write "not measured" rather than guess the gain. When one is done, delete its section.

| Optimization | Saves | Gain |
|---|---|---|
| [Pre-allocate lists](#pre-allocate-lists) | Memory | Peak 101 MB to 63 MB |
| [Smaller `Element`](#smaller-element) | Memory | Then to 54 MB |
| [No full JSON tree](#no-full-json-tree) | Memory | Then to about 25 MB, an estimate |
| [Scan the text once](#scan-the-text-once) | Time | Not measured; reading JSON is 58% of parsing |
| [Build paths only for errors](#build-paths-only-for-errors) | Time | Not measured |
| [Write into one string](#write-into-one-string) | Time | Not measured |
| [Find an item without counting](#find-an-item-without-counting) | Time | At most 0.3 s of adding 10,000 entries |
| [Validate without path text](#validate-without-path-text) | Time | Not measured |
| [Ask without copying text](#ask-without-copying-text) | Time | Not measured |
| [Edit with classes without path text](#edit-with-classes-without-path-text) | Time | Not measured |
| [Anonymize without walking for each rule](#anonymize-without-walking-for-each-rule) | Time | At most three quarters |
| [Compare without copying text](#compare-without-copying-text) | Time | Not measured |

## How the numbers were measured

A release build parsed a generated Bundle of 10,000 near-identical Observations, 6.5 MB of JSON.
Memory is what an allocator that counts bytes saw, without the text itself.

On real data, measure with `cargo bench --bench speed`: [test-stand.md](test-stand.md#speed) has its cases and today's results.
Synthea's largest Bundle, 57 MB, has a peak of 474 MB counted this way: 255 MB is the `Resource`. The system gave 530 MB for it.

For the generated Bundle, parsing takes 0.25 s, 0.15 s of it in `json::read`. The peak is 101 MB: 46 MB for the JSON tree, and 55 MB for the `Resource`.
The gains come from prototypes that haven't run the tests.

## Pre-allocate lists

A `Vec` that gets one `Element` reserves room for four: 416 bytes for 104. FHIR is full of such short lists, as in `"coding": [{...}]`.

Create them with `Vec::with_capacity`:

- In `json::build`, with the number of fields. This is exact.
- In `parse_fields`, with `fields.len()`. This is close.

**Gain:** the peak falls from 101 MB to 63 MB, and the `Resource` from 55 MB to 33 MB. Parsing is about 4% faster.

**Watch for:** `fields.len()` is too low for `"given": ["Anna", "Maria"]`, one field but two elements, so the list grows as it does today.
Counting array items fixes that in five more lines, but saved only 0.2 MB here. Calling `shrink_to_fit` at the end instead saves as much memory, but less time.

## Smaller `Element`

Each `Element` reserves 40 bytes for metadata such as `_birthDate`, which is rare.

Change `metadata: Option<Value>` to `Option<Box<Value>>`, which takes 8 bytes. An `Element` shrinks from 104 bytes to 72.

**Gain:** on top of pre-allocated lists, the peak falls from 63 MB to 54 MB, and the `Resource` from 33 MB to 24 MB.

**Watch for:** an element that does have metadata costs one more allocation.

## No full JSON tree

`json::read` builds a tree of the whole text before `parse_resource` starts, so at the end both trees are in memory.

Read one object's fields, parse them, free them, then go on.

**Gain:** the peak falls to little more than the `Resource`: about 25 MB after the two above. This is an estimate, not tried.

**Watch for:** a duplicate key anywhere must still give only `DUPLICATE_KEY`. So the whole text must be checked first, which costs time.
Decide this together with the next one, as both replace `json::build`.

## Scan the text once

In `{"a": {"b": {"c": 1}}}`, the `1` is scanned again at every level, because `json::parts` finds where each value ends by scanning all of it.

A 1 MB string shows it:

| Arrays around it | `json::read` |
|---|---|
| 1 | 0.4 ms |
| 10 | 1.9 ms |
| 50 | 8.3 ms |
| 90 | 14.2 ms |

The worst case found: 99 MB of `0,0,0,...` inside 97 levels takes 32 s before it is `TOO_LARGE`, as each level scans it all before its values are counted.

Read objects and arrays with a serde `Visitor`, which goes through the text once.

**Gain:** not measured. It can only save part of the 0.15 s that `json::read` takes.

**Watch for:** numbers must keep their exact text, such as `75.50`, and the limits on nesting and values must stay.
It makes `serde` a direct dependency, so ask first. `serde_json` already brings it in.

## Build paths only for errors

`parse_fields` and `parse_element` write a path such as `Bundle.entry[3].resource.status` for every element, but only errors use it.

Pass the parts down instead, such as a name, an index and a link to the parent. Join them when there is an error.

**Gain:** not measured.

**Watch for:** the paths in errors must stay the same. The cases in `tests/corpus/invalid` check them.
`check_url` also reads the path, to see whether an extension is inside another.

## Write into one string

`to_json` makes a string for each value, and joins them into a new one at each level. So text five levels deep is copied at least five times.

Pass one `&mut String` down, and add to its end.

**Gain:** not measured. Writing the Bundle takes 0.10 s today.

**Watch for:** nothing known. The round-trip tests cover it.

## Find an item without counting

`bundle.add("entry", ...)` walks over every entry to find the last one. So each entry added makes the next one slower:

| Entries | Added one by one | Set at once, as a `Vec` |
|---|---|---|
| 10,000 | 0.3 s | 0.01 s |
| 20,000 | 1.5 to 1.8 s | 0.02 s |

Search from the end in `Parent::change`, and count the items only for an error or an index.

**Gain:** not measured. At most the difference between the columns.

**Watch for:** `add` must still put an item beside the others when another element follows them. `tests/edit.rs` checks it.

## Validate without path text

`validate` makes `Patient.name[0].given[1]` for every element, but only an error needs it. It also lists a type's required elements again for each element of that type.

Pass the parent's path as a chain of names and indexes, and write it out only for an error. Keep each type's required names in `meta::Type`.

**Gain:** not measured. **Watch for:** the paths must stay those of `parse`.

## Ask without copying text

`validate_with` copies the system and code of each `Coding` into a new `Question`: 107,486 times for one of Synthea's Bundles, though only 335 differ.

Let a `Question` borrow its text, as a `Cow<str>`.

**Gain:** not measured.

**Watch for:** it changes the API. To keep a question, as when collecting them, the caller must then copy it.

## Edit with classes without path text

`patient.name().at(0).given().at(1).set("Jim")` copies the path so far at each step, then writes it as `name[0].given[1]`, which `Resource::set` splits again.

Let `Edit` pass its steps to `Parent::change` as they are.

**Gain:** not measured.

**Watch for:** it needs a second way into `Resource`, besides a path as text.

## Anonymize without walking for each rule

The anonymizer in `poc/` calls its `walk` for each rule, which writes the path of every element again: for 5,000 Patients in a Bundle, 2.8 s.

Walk once, and again only after a rule that changed something.

**Gain:** at most three quarters: a version with a tree of its own took 0.7 s.

**Watch for:** a rule sees what the ones before it changed, such as the `id` that `dateShift` uses.

## Check a resource in one walk

The validator in `poc/` walks the whole resource once to follow references and once for the rules, and writes the path of every element each time, though only an issue needs one: for the largest Synthea Bundle, 57 MB, 12 s in total.

Do both in one walk, and write a path only for an issue.

**Gain:** not measured, nor is how much of the 12 s the walks take. Measure that first.

**Watch for:** a reference may lead to an entry that comes later in the Bundle.

## Compare without copying text

`name.where(use = 'official')` in `ironfly-fhirpath` copies `official` and each `use` into a new `String` to compare them. `value > 1.5` also reads both numbers from their text each time.

Let the computed values borrow, as `Element::text` does.

**Gain:** not measured. It matters most for the table maker, which evaluates each path on every resource.

**Watch for:** the text in a path lives as long as the path, not the resource, and a result may outlive the path.
