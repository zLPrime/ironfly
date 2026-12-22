# Ironfly

Reads FHIR R4 JSON into a tree, creates and edits resources, and writes them back without losing anything.

Experimental: no releases, no stable API, no support.

```rust
let json = r#"{"resourceType":"Observation","status":"final","valueQuantity":{"value":75.50,"unit":"kg"}}"#;
let resource = ironfly::parse(json).unwrap();

print!("{resource}");
assert_eq!(resource.to_json(), json); // Still 75.50, not 75.5.
```

prints

```text
Observation
  status: code = final
  value[x]: Quantity
    value: decimal = 75.50
    unit: string = kg
```

## Reading

Code reads any element by its R4 name, with its type:

```rust
let resource = ironfly::parse(r#"{"resourceType":"Observation","status":"final","valueQuantity":{"value":75.50,"unit":"kg"}}"#).unwrap();

let value = resource.get("value[x]").unwrap();
assert_eq!(value.type_name(), "Quantity");
let number = value.get("value").unwrap();
assert_eq!(number.text().unwrap(), "75.50"); // The exact text,
assert_eq!(number.as_f64(), Some(75.5)); // or a number.
```

`all` gives every item of a repeating element, `extension` finds one by URL, and `resource` reads one nested in `contained` or a Bundle. [docs/spec.md](docs/spec.md) lists the rest.

## Creating and editing

```rust
use ironfly::{Object, Resource};

let mut patient = Resource::new("Patient").unwrap();
patient.set("birthDate", "1974-12-25").unwrap();
patient.add("name", Object::new().with("family", "Chalmers").with("given", ["Peter", "James"])).unwrap();
patient.set("name[0].given[1]", "Jim").unwrap();
assert!(patient.set("birthDate", "yesterday").is_err()); // Checked like JSON. Nothing changed.
```

## Errors

The parser reports every error at once, and never repairs or drops input. It returns a resource or errors, never both. [docs/spec.md](docs/spec.md) lists the categories.

```rust
let json = r#"{"resourceType":"Patient","active":"yes","birthDate":"yesterday"}"#;
let errors = ironfly::parse(json).unwrap_err();

assert_eq!(errors.len(), 2);
assert_eq!(errors[1].category, "INVALID_PRIMITIVE");
assert_eq!(errors[1].path, "Patient.birthDate");
assert_eq!(errors[1].message, "not a valid date");
```

## Limits

- It reads every R4 resource. `meta/r4.txt`, generated from the official definitions, lists what it knows.
- It parses but doesn't validate: a missing `status` is fine.
- Text over 100 MB, 3 million values or 100 levels of nesting is `TOO_LARGE`.

## Use

It isn't published, so use its path. It needs Rust 1.88.

```toml
[dependencies]
ironfly = { path = "../ironfly" }
```

`cargo run --example parse -- patient.json` prints a file's tree or errors; without a path it reads stdin.

## Test

```sh
cargo test                      # Every case, offline
dotnet run tests/report.cs      # Every suite but the next two, with a line for each; about 15 minutes; needs .NET 10 and Java 17
dotnet run tests/synthea.cs     # Synthea's patients through the validator; takes about an hour
dotnet run tests/fuzz.cs        # Fuzzes the parser for an hour; also needs cargo-fuzz
cargo bench --bench speed       # Speed and memory against their targets, on Synthea's data
dotnet run meta/r4.cs           # Writes meta/r4.txt from the official definitions
```

The validator uses the Java whose path you pass after `--`, else one unpacked into `target/validator/java`, else the one on your `PATH`. Java 17 or later is needed: java.com still offers Java 8. [docs/test-stand.md](docs/test-stand.md) explains the cases, each suite's own command and [the fuzzer](docs/test-stand.md#fuzzing).

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
