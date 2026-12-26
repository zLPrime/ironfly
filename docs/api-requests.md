# API requests

What programs built on Ironfly miss in its [API](spec.md#reading). They come from the [proofs of concept](plan.md#phase-7-proofs-of-concept), which never change the API themselves.
None is agreed on.

Add one even if there is a way around it: the call that is missing, what it is for, and how the program manages without it.
When one is accepted, it becomes a stage in the plan. When one is refused, [Decisions](plan.md#decisions) says why. Then delete its section.

| Request | For | Without it |
|---|---|---|
| [Remove a value, but not its metadata](#remove-a-value-but-not-its-metadata) | Anonymizer | Left out |
| [Every element with its path](#every-element-with-its-path) | Anonymizer | 50 lines, and slower |
| [Whether R4 has a type](#whether-r4-has-a-type) | Anonymizer | 15 lines, which only work in this repository |
| [A value from JSON text](#a-value-from-json-text) | Anonymizer | 24 lines, and a decimal needs quotes |
| [An element's name in JSON](#an-elements-name-in-json) | Anonymizer | 7 lines |

## Remove a value, but not its metadata

```rust
patient.remove_value("birthDate")?;
```

```text
"birthDate": "1974-12-25", "_birthDate": { "id": "a" }   ->   "_birthDate": { "id": "a" }
```

**For** the anonymizer's `redact`, when an earlier rule keeps an extension on the value, such as the time of birth on a `birthDate`. `remove` takes both, and `set` with an `Object` keeps the value.

**Without it,** the anonymizer refuses such rules. Microsoft's own tests and sample rules have none.

**A way around it is too complicated:** no call turns an `Element` into an `Input`, so everything around the value has to be copied into an `Object`, element by element. Two trials gave the right results, but:

- One took 84 lines, and 17 s instead of 0.2 for 1,500 names with an extension on each.
- The other took 91 lines, and repeats R4's rules on empty elements and extensions.

## Every element with its path

```rust
for (path, element) in patient.walk() { .. }   // name[0].given[1]
```

**For** each rule of the anonymizer: `nodesByType('HumanName')` finds elements at any depth, and `set` and `remove` need their paths. `children()` reaches them all, but doesn't tell whether an element repeats, so whether its path is `name[0]` or `name`.

**Without it,** 50 lines in `poc/anonymizer/src/walk.rs` ask an empty resource, where `remove("name[0]")` gives `false`, but `remove("birthDate[0]")` an error. A Bundle of 5,000 Patients takes 2.8 s instead of 1.2.

**Less would do:** with only `Element::repeats()`, the caller's own walk is short.

## Whether R4 has a type

```rust
Element::is_type_name("date")   // true, but false for "Date"
```

**For** the anonymizer to refuse `nodesByType('Date')`, which would match nothing and leave the dates readable.

**Without it,** 15 lines in `poc/anonymizer/src/rules.rs` read `meta/r4.txt`, which isn't part of the API. Software outside this repository can't: it needs its own list of R4's types.

## A value from JSON text

```rust
patient.set("address[0]", Input::from_json(r#"{"city": "x"}"#)?)?;
```

**For** the `replaceWith` of the anonymizer's `substitute`.

**Without it,** 24 lines in `poc/anonymizer/src/rules.rs` turn a `serde_json::Value` into an `Input`. That loses the last zero of `75.50`, so a decimal needs quotes.

## An element's name in JSON

```rust
element.json_name()   // valueQuantity, where name() is value[x]
```

**For** a rule of the anonymizer such as `Observation.valueQuantity`.

**Without it,** 7 lines in `poc/anonymizer/src/path.rs` compare `value` and `type_name()`. `walk.rs` builds the name.
