# Ironfly

Reads FHIR R4 JSON into a tree and writes it back without losing anything.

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

## Errors

The parser stops at the first error, and never repairs or drops input:

```rust
let error = ironfly::parse(r#"{"resourceType":"Patient","birthDate":"yesterday"}"#).unwrap_err();

assert_eq!(error.category, "INVALID_PRIMITIVE");
assert_eq!(error.path, "Patient.birthDate");
assert_eq!(error.message, "not a valid date");
```

[docs/spec.md](docs/spec.md) lists the categories.

## Limits

- It reads every R4 resource. `meta/r4.txt`, generated from the official definitions, lists what it knows.
- Resources inside others, such as in `contained`, stay raw JSON.
- It parses but doesn't validate: a missing `status` is fine.
- The tree can be printed, but its elements can't be read from code yet.

## Use

It isn't published, so use its path. It needs Rust 1.88.

```toml
[dependencies]
ironfly = { path = "../ironfly" }
```

## Test

```sh
cargo test                      # Every case, offline
dotnet run tests/firely.cs      # The same files through Firely; needs .NET 10
dotnet run tests/validator.cs   # The HL7 validator; also needs Java 17
dotnet run tests/examples.cs    # Every official R4 example, through Ironfly and Firely
dotnet run meta/r4.cs           # Writes meta/r4.txt from the official definitions
```

The validator uses the Java whose path you pass after `--`, else one unpacked into `target/validator/java`, else the one on your `PATH`. Java 17 or later is needed: java.com still offers Java 8.

[docs/test-stand.md](docs/test-stand.md) explains the cases.
