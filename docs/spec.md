# Spec

Ironfly is a Rust library that reads FHIR R4 (4.0.1) JSON into a generic resource tree, creates and edits such trees, and writes them back without losing anything.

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

**Out of scope:** XML, REST, following references.
**Later** ([plan](plan.md), phases 4 to 6): typed classes, required elements, reference targets, R4's own codes, terminology, FHIRPath, profile validation, patch.

## Behaviour

- **Decimals** keep their exact text: `75.50` never becomes `75.5`.
- **Primitives** must match their FHIR format.
- **Primitive metadata:** `birthDate` and `_birthDate` form one element. In arrays, `given` and `_given` line up by position, with `null` filling gaps. `null` is an error anywhere else.
- **Choices:** `value[x]` takes one alternative and remembers its type.
- **Repeating elements** are always non-empty arrays and keep their order.
- **Extensions** need a `url`, kept exactly, plus either a value or nested extensions.
  The `url` is absolute, such as `http://example.org/x`, and not a URN. Only a part of a complex extension may have a relative one, such as `code`.
- **Missing required elements** are accepted, except `Extension.url`. Catching the rest is validation, which comes in stage 18.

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

## Creating and editing

```rust
let mut patient = Resource::new("Patient")?;
patient.set("birthDate", "1974-12-25")?;
patient.add("name", Object::new().with("family", "Chalmers").with("given", ["Peter", "James"]))?;
patient.set("name[0].given[1]", "Jim")?;               // Replaces James
patient.set("meta.lastUpdated", "2026-12-22T09:30:10Z")?; // Creates meta
patient.remove("name[0].given[0]")?;

patient.set("birthDate", "yesterday")  // Err: Patient.birthDate INVALID_PRIMITIVE. It is still 1974-12-25
```

Each edit makes the checks `parse` makes, and works in full or changes nothing. So a resource is as valid after an edit as after `parse`.

```rust
impl Resource { // Also Clone, to keep the original
    fn new(type_name: &str) -> Result<Resource, Vec<Error>>;                          // Without elements
    fn set(&mut self, path: &str, value: impl Into<Input>) -> Result<(), Vec<Error>>; // Creates or replaces
    fn add(&mut self, path: &str, value: impl Into<Input>) -> Result<(), Vec<Error>>; // One more item of a repeating element
    fn remove(&mut self, path: &str) -> Result<bool, Vec<Error>>;                     // false if it wasn't there
}

/// The elements of a complex value, such as a HumanName.
impl Object {
    fn new() -> Object;
    fn with(self, name: &str, value: impl Into<Input>) -> Object;
}

/// From &str, String, bool, i32, Object, Resource, and a Vec or array of one of them.
pub struct Input { .. }
```

**Paths** are those of errors, without the type: `name[0].given[1]`, or `entry[3].resource.birthDate` inside a nested resource.

- A missing parent is created if it doesn't repeat, such as `meta`. An item must exist: `name[0].family` on a Patient without names is `INVALID_CARDINALITY`.
- A repeating element without an index means all its items: `set` takes an array, and `remove` removes them all.
- `add` on an element that doesn't repeat, such as `birthDate`, is `INVALID_CARDINALITY`.
- A new choice needs its type, such as `valueQuantity`. `value[x]` finds the one that is there.
- A path into a choice of another type, such as `valuePeriod.start` where there is a `valueQuantity`, is `MULTIPLE_CHOICES`.

**Values**

- Text works for every primitive, just as `text()` returns it: `"75.50"` for a decimal, `"true"` for a boolean. `bool` and `i32` work only for their own types, and `i32` for a decimal.
  There is no `f64`: it would turn `75.50` into `75.5`.
- The same name twice in an `Object` is `MALFORMED_JSON`, like a duplicate key.
- An `Object` for a primitive is its metadata, as `children()` reads it. There is no `_birthDate` and no `null`:

```rust
patient.add("birthDate.extension", Object::new()
    .with("url", "http://hl7.org/fhir/StructureDefinition/patient-birthTime")
    .with("valueDateTime", "1974-12-25T14:35:45-05:00"))?;
```

**What an edit replaces**

- `set` on a primitive replaces its value and keeps its metadata, or the reverse for an `Object`.
- `set` on anything else replaces all of it: a complex element, every item of an array, or a choice of another type, such as `valueString` over `valueQuantity`.
- Removing the last element inside another is `EMPTY_ELEMENT`: remove the outer one instead. A resource may be empty, and a primitive with a value needs no metadata.
- Removing an extension's `url` or only value is `INVALID_EXTENSION`.

**Limits:** nesting over 100 levels is `TOO_LARGE`. Size and the number of values aren't checked, as each edit would have to count the whole resource. So `parse` may refuse the JSON of a resource grown past them.

There is no `get_mut`: two elements reached that way could be swapped, such as a `status` with a `gender`, without any check.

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
