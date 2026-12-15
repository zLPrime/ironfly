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
**Later** ([plan](plan.md), phases 4 and 5): required elements, reference targets, R4's own codes, terminology, FHIRPath, profile validation, writing and patch.

## Behaviour

- **Decimals** keep their exact text: `75.50` never becomes `75.5`.
- **Primitives** must match their FHIR format.
- **Primitive metadata:** `birthDate` and `_birthDate` form one element. In arrays, `given` and `_given` line up by position, with `null` filling gaps. `null` is an error anywhere else.
- **Choices:** `value[x]` takes one alternative and remembers its type.
- **Repeating elements** are always non-empty arrays and keep their order.
- **Extensions** need a `url`, kept exactly, plus either a value or nested extensions.
  The `url` is absolute, such as `http://example.org/x`, and not a URN. Only a part of a complex extension may have a relative one, such as `code`.
- **Missing required elements** are accepted, except `Extension.url`. Catching the rest is validation, which comes in stage 16.

## Reading

```rust
let quantity = observation.get("valueQuantity")?;  // Or get("value[x]"), whichever type it took
quantity.get("value")?.text()      // Some("75.50"): the exact text
quantity.get("value")?.as_f64()    // Some(75.5)
patient.extension("http://hl7.org/fhir/us/core/StructureDefinition/us-core-race")?
```

Code reads a parsed resource without copying it. A missing element, or a value of another type, gives `None`: nothing is converted or guessed.

```rust
impl Resource {
    fn resource_type(&self) -> &str;                                   // Patient
    fn get(&self, name: &str) -> Option<&Element>;                     // The first item: name, value[x] or valueQuantity
    fn all(&self, name: &str) -> impl Iterator<Item = &Element>;       // Every item, in order
    fn extension(&self, url: &str) -> Option<&Element>;                // The first extension with exactly this url
    fn extensions(&self, url: &str) -> impl Iterator<Item = &Element>; // Every one, in order
    fn children(&self) -> impl Iterator<Item = &Element>;              // Every element, in order
}

impl Element {
    // The same get, all, extension, extensions and children.
    // A primitive's children are its metadata: id and extension, from _birthDate.
    fn name(&self) -> &str;                       // As defined: given, value[x]
    fn type_name(&self) -> &str;                  // decimal, Quantity; for a choice, the type it took
    fn text(&self) -> Option<Cow<str>>;           // A primitive's value: 75.50, true, 1974-12, an unescaped string
    fn as_bool(&self) -> Option<bool>;            // boolean
    fn as_i32(&self) -> Option<i32>;              // integer, positiveInt, unsignedInt
    fn as_f64(&self) -> Option<f64>;              // decimal and the integer types
    fn as_date_time(&self) -> Option<DateTime>;   // date, dateTime, instant
    fn as_time(&self) -> Option<Time>;            // time
    fn resource(&self) -> Option<&Resource>;      // A nested resource, as in contained or Bundle.entry.resource
}

/// As precise as its text: 1974-12 has no day.
pub struct DateTime<'a> { year: u16, month: Option<u8>, day: Option<u8>, time: Option<Time<'a>> }

/// 09:30:10.250+01:00 has the fraction "250" and the offset Some(60), in minutes. A time alone has no offset.
pub struct Time<'a> { hour: u8, minute: u8, second: u8, fraction: &'a str, offset: Option<i16> }
```

- An item with only metadata, such as a `null` in `given` filled by `_given`, has no `text()`.
- A date written with JSON escapes, such as `"\u0032015"`, has no `as_date_time()` or `as_time()`, as `Time` borrows its fraction from the JSON text. Its `text()` is right.
- Names are R4's, not resource-specific helpers: a gateway finds the patient with `get("subject")` or `get("patient")` itself.

## Errors

The parser reports every error in one run, and never repairs or drops input: it returns a resource or errors, never both.

```rust
pub fn parse(json: &str) -> Result<Resource, Vec<Error>>;
pub struct Error { pub category: &'static str, pub path: String, pub message: String }
```

Each error has a category, a path, and a message. A path counts items from 0: `Bundle.entry[3].resource.name[0].given[1]`.
Errors come in the order of the JSON.

- **Malformed JSON** stops the parser at once: after it, positions mean nothing. So does JSON over a [limit](#limits).
- **An element with an error** isn't checked further, but the elements beside it, and the other items of its array, are.
- **A resource without a valid `resourceType`** isn't checked at all: without a type, its elements mean nothing.
- **One error per mistake:** a second choice is `MULTIPLE_CHOICES`, and its value isn't checked.
  An extension whose `url` has an error isn't also missing one.

| Category | Example |
|---|---|
| `MALFORMED_JSON` | Bad syntax, a duplicate key |
| `TOO_LARGE` | Nesting over 100 levels, or over another [limit](#limits) |
| `MISSING_RESOURCE_TYPE` | No `resourceType` |
| `UNSUPPORTED_RESOURCE` | `"resourceType": "Patients"` |
| `UNKNOWN_ELEMENT` | `favouriteColour` on Patient |
| `INVALID_TYPE` | `"active": "true"` |
| `EMPTY_ELEMENT` | `"name": [{}]` |
| `INVALID_CHOICE` | `valueAddress` on Observation |
| `MULTIPLE_CHOICES` | `valueString` and `valueInteger` together |
| `INVALID_CARDINALITY` | An array for `birthDate`, or an object for `name` |
| `INVALID_PRIMITIVE` | `"birthDate": "yesterday"` |
| `INVALID_EXTENSION` | No `url`, or `"url": "race"` outside a complex extension |

## Limits

A short text can need far more memory than its size: without a limit, 10 MB of `0,0,0,...` deep inside extensions took 4.2 GB.

| Limit | Most allowed | Largest of 3,469 real files |
|---|---|---|
| Size | 100 MB (100,000,000 bytes) | 57 MB |
| Values: each object, array, string, number, boolean and null, but not keys | 3,000,000 | 1,341,098 |
| Nesting | 100 levels | 26 |

The files are Synthea's patients and the official R4 examples.
JSON over a limit is `TOO_LARGE`, not `MALFORMED_JSON`, as R4 keeps [`too-long`](https://hl7.org/fhir/R4/valueset-issue-type.html) apart from `structure`.

The limits are constants in `src/json.rs`. The caller may be able to set them later.
