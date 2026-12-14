# Spec

Ironfly is a Rust library that reads FHIR R4 (4.0.1) JSON into a generic resource tree and writes it back without losing anything.

```json
{
  "resourceType": "Observation",
  "status": "final",
  "valueQuantity": { "value": 75.50, "unit": "kg" }
}
```

becomes

```text
Observation
  status: code = final
  value[x]: Quantity
    value: decimal = 75.50
    unit: string = kg
```

## Parts

| Part | Job |
|---|---|
| Metadata (`meta/r4.txt`) | Lists each type's elements, their types and how many are allowed |
| Model | Holds any resource as a tree; no struct per resource; code can read every value |
| Parser | Turns JSON into the tree, guided by metadata |
| Writer | Turns the tree into JSON, guided by the same metadata |

`r4.txt` is generated from the official R4 definitions, so no resource needs Rust code:

```text
Patient
  name          0..*  HumanName
  birthDate     0..1  date
  deceased[x]   0..1  boolean dateTime
```

## Scope

- **Resources:** every R4 resource, alone or nested, as in `contained` or `Bundle.entry.resource`.
- **Primitives:** every R4 primitive. `xhtml` is checked only as a string: its XHTML rules are invariants, which are validation.
- **Complex types:** every R4 data type.

| Element in the JSON | What happens |
|---|---|
| In R4 | Parsed |
| Not in R4 | `UNKNOWN_ELEMENT` |
| A nested resource | Parsed as the type its own `resourceType` names |

**Out of scope:** XML, REST, following references, code generation.
**Later** ([plan](plan.md), phase 4): terminology, FHIRPath, profile validation, writing and patch.

## Behaviour

- **Decimals** keep their exact text: `75.50` never becomes `75.5`.
- **Primitives** must match their FHIR format.
- **Primitive metadata:** `birthDate` and `_birthDate` form one element. In arrays, `given` and `_given` line up by position, with `null` filling gaps. `null` is an error anywhere else.
- **Choices:** `value[x]` takes one alternative and remembers its type.
- **Repeating elements** are always non-empty arrays and keep their order.
- **Extensions** need a `url`, kept exactly, plus either a value or nested extensions.
- **Missing required elements** are accepted, except `Extension.url`. Catching the rest is validation.

## Errors

The parser reports every error in one run, and never repairs or drops input: it returns a resource or errors, never both.

```rust
pub fn parse(json: &str) -> Result<Resource, Vec<Error>>;
pub struct Error { pub category: &'static str, pub path: String, pub message: String }
```

Each error has a category, a path, and a message. A path counts items from 0: `Bundle.entry[3].resource.name[0].given[1]`.
Errors come in the order of the JSON.

- **Malformed JSON** stops the parser at once: after it, positions mean nothing.
- **An element with an error** isn't checked further, but the elements beside it, and the other items of its array, are.
- **A resource without a valid `resourceType`** isn't checked at all: without a type, its elements mean nothing.
- **One error per mistake:** a second choice is `MULTIPLE_CHOICES`, and its value isn't checked.
  An extension whose `url` has an error isn't also missing one.

| Category | Example |
|---|---|
| `MALFORMED_JSON` | Bad syntax, a duplicate key, nesting over 100 levels |
| `MISSING_RESOURCE_TYPE` | No `resourceType` |
| `UNSUPPORTED_RESOURCE` | `"resourceType": "Patients"` |
| `UNKNOWN_ELEMENT` | `favouriteColour` on Patient |
| `INVALID_TYPE` | `"active": "true"` |
| `EMPTY_ELEMENT` | `"name": [{}]` |
| `INVALID_CHOICE` | `valueAddress` on Observation |
| `MULTIPLE_CHOICES` | `valueString` and `valueInteger` together |
| `INVALID_CARDINALITY` | An array for `birthDate`, or an object for `name` |
| `INVALID_PRIMITIVE` | `"birthDate": "yesterday"` |
| `INVALID_EXTENSION` | No `url` |
