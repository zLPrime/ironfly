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
| Model | Holds any resource as a tree; no struct per resource |
| Parser | Turns JSON into the tree, guided by metadata |
| Writer | Turns the tree into JSON, guided by the same metadata |

Adding a resource or type means editing `r4.txt` only:

```text
Patient
  name          0..*  HumanName
  birthDate     0..1  date
  deceased[x]   0..1  boolean dateTime
```

## Scope

- **Resources:** Patient and Observation, with all their R4 elements.
- **Primitives:** base64Binary, boolean, canonical, code, date, dateTime, decimal, id, instant, integer, markdown, positiveInt, string, time, unsignedInt, uri, url.
- **Complex types:** Address, Annotation, Attachment, BackboneElement, CodeableConcept, Coding, ContactPoint, Element, Extension, HumanName, Identifier, Meta, Period, Quantity, Range, Ratio, Reference, SampledData.

| Element in the JSON | What happens |
|---|---|
| In R4, type listed above | Parsed |
| In R4, other type (such as `text`, `contained`, Timing) | Kept as raw JSON |
| Not in R4 | `UNKNOWN_ELEMENT` |

**Out of scope:** XML, REST, FHIRPath, profile validation, terminology, following references, code generation.

## Behaviour

- **Decimals** keep their exact text: `75.50` never becomes `75.5`.
- **Primitives** must match their FHIR format.
- **Primitive metadata:** `birthDate` and `_birthDate` form one element. In arrays, `given` and `_given` line up by position, with `null` filling gaps. `null` is an error anywhere else.
- **Choices:** `value[x]` takes one alternative and remembers its type.
- **Repeating elements** are always non-empty arrays and keep their order.
- **Extensions** need a `url`, kept exactly, plus either a value or nested extensions.
- **Missing required elements** are accepted, except `Extension.url`. Catching the rest is validation.

## Errors

The parser stops at the first error and never repairs or drops input. Each error has a category, a path such as `Observation.value[x]`, and a message.

| Category | Example |
|---|---|
| `MALFORMED_JSON` | Bad syntax, a duplicate key, nesting over 100 levels |
| `MISSING_RESOURCE_TYPE` | No `resourceType` |
| `UNSUPPORTED_RESOURCE` | `"resourceType": "Encounter"` |
| `UNKNOWN_ELEMENT` | `favouriteColour` on Patient |
| `INVALID_TYPE` | `"active": "true"` |
| `EMPTY_ELEMENT` | `"name": [{}]` |
| `INVALID_CHOICE` | `valueAddress` on Observation |
| `MULTIPLE_CHOICES` | `valueString` and `valueInteger` together |
| `INVALID_CARDINALITY` | An array for `birthDate`, or an object for `name` |
| `INVALID_PRIMITIVE` | `"birthDate": "yesterday"` |
| `INVALID_EXTENSION` | No `url` |
