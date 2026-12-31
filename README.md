# Ironfly

Reads FHIR R4 JSON into a tree, creates and edits resources, and writes them back without losing anything.

Experimental: no releases, no stable API, no support.

```rust
let json = r#"{"resourceType":"Observation","status":"final","valueQuantity":{"value":75.50,"unit":"kg"}}"#;
let resource = ironfly::parse(json).unwrap();
print!("{resource}"); // The tree below.
assert_eq!(resource.to_json(), json); // Still 75.50, not 75.5.
```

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
let resource = ironfly::parse(r#"{"resourceType":"Observation","valueQuantity":{"value":75.50}}"#).unwrap();
let number = resource.get("valueQuantity").unwrap().get("value").unwrap();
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

## Typed classes

`ironfly-typed` has a class for each R4 type, over the same data. The compiler checks names and types:

```rust
use ironfly_typed::{HumanName, Patient};
let name = HumanName::new().family("Chalmers").given(["Peter", "James"]);
let mut resource = Patient::new().birth_date("1974-12-25").name([name]).build().unwrap();
Patient::edit(&mut resource).unwrap().name().at(0).given().at(1).set("Jim").unwrap();
let birth_date = Patient::read(&resource).unwrap().birth_date().unwrap(); // `birth_dat` wouldn't compile.
assert_eq!(birth_date.value().unwrap().year, 1974);
```

## Errors

The parser reports every error at once, and never repairs or drops input. It returns a resource or errors, never both. `validate` then checks required elements, references and the codes R4 lists. `validate_with` also asks your function about the rest, such as LOINC's: it can call a terminology server. [docs/spec.md](docs/spec.md) lists the categories.

```rust
let errors = ironfly::parse(r#"{"resourceType":"Patient","active":"yes","birthDate":"yesterday"}"#).unwrap_err();
assert_eq!(errors[1].category, ironfly::Category::InvalidPrimitive);
assert_eq!(errors[1].path, "Patient.birthDate");
let binary = ironfly::parse(r#"{"resourceType":"Binary","contentType":"png"}"#).unwrap(); // `validate` accepts it.
assert!(binary.validate_with(|question| ironfly::Answer::Invalid(format!("no {}", question.code))).is_err());
```

## Limits

- It reads every R4 resource. A missing `status`, a `gender` of `"M"` or a Medication as `subject` is fine for `parse`: `validate` reports them. `meta/r4.txt`, which `meta/r4.cs` generates from the official definitions, lists what it knows.
- Text over 100 MB, 3 million values or 100 levels of nesting is `TOO_LARGE`.

## Use

It isn't published, so use its path. It needs Rust 1.88.

```toml
[dependencies]
ironfly = { path = "../ironfly" }
ironfly-typed = { path = "../ironfly/typed" } # Only for the typed classes
```

`cargo run --example parse -- patient.json` prints a file's tree or errors; without a path it reads stdin. [`examples/redact.rs`](examples/redact.rs) removes every name from a patient. `ironfly-fhirpath`, in `fhirpath/`, finds elements with [a FHIRPath](docs/spec.md#fhirpath), such as `name.given.first()`. `cargo run --release -p ironfly-web` starts a [website](poc/web/README.md) to try [the anonymizer](poc/anonymizer/README.md), which removes personal data by rules, and [the validator](poc/validator/README.md), which also checks R4's own rules, such as that a Period must not end before it starts. [The table maker](poc/table-maker/README.md), also on it, turns resources into a CSV file.

## Test

```sh
cargo test                      # Every case, offline
dotnet run tests/report.cs      # Every suite but Synthea, fuzzing and terminology, with a line for each; about 20 minutes; needs .NET 10 and Java 17
```

The validator uses the Java whose path you pass after `--`, else one unpacked into `target/validator/java`, else the one on your `PATH`. Java 17 or later is needed: java.com still offers Java 8. [docs/test-stand.md](docs/test-stand.md) explains the cases, each suite's own command and [the fuzzer](docs/test-stand.md#fuzzing).

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
