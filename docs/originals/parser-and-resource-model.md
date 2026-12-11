# FHIR R4 JSON Parser and Resource Model
**Technical Requirements Specification — Version 1.0**

## 1. Project objective

Implement a language-independent FHIR R4 resource model and JSON serialization/deserialization engine.

The implementation must support a deliberately limited subset of FHIR while preserving the architectural foundations necessary for future support of:

- FHIRPath expression evaluation.
- StructureDefinition interpretation.
- Profile validation.
- Additional FHIR resources and data types.

The project is an independent implementation of the HL7 FHIR R4 specification (4.0.1).

It must not depend on Firely, HAPI FHIR, or other existing FHIR SDKs.

## 2. Architectural requirements

The implementation must separate three concerns:

### 2.1 Metadata layer

Describes the structure of FHIR resources and data types.

It must provide:
- Resource definitions.
- Data type definitions.
- Element names and paths.
- Element types.
- Cardinalities (minimum and maximum occurrences).
- Primitive versus complex type classification.
- Choice element definitions.
- Repeating element definitions.

Metadata must be independent of resource instances.

### 2.2 Runtime model

Represents parsed FHIR resources independently of their original JSON representation.

It must support:
- Primitive elements.
- Complex elements.
- Repeating elements.
- Choice elements.
- Element identifiers and extensions.
- Resource references.
- Nested structures.

The runtime model must not require a dedicated programming-language class for every FHIR resource or data type.

### 2.3 Serialization layer

Responsible for:
- Parsing FHIR JSON into runtime objects.
- Serializing runtime objects into FHIR JSON.
- Preserving FHIR-specific JSON representation rules.
- Reporting malformed or structurally invalid input.

Parsing and serialization must use the same metadata definitions.

## 3. Functional requirements

### FR-01: Resource identification

The parser must identify resources using the `resourceType` property.

Initially supported resource types:

- Patient
- Observation

Unknown resource types must produce a structured unsupported-resource error.

### FR-02: Primitive data types

The implementation must support:

| Type | JSON representation |
|---|---|
| boolean | Boolean |
| integer | Number |
| decimal | Number |
| string | String |
| code | String |
| id | String |
| uri | String |
| url | String |
| date | String |
| dateTime | String |
| instant | String |
| time | String |
| positiveInt | Number |
| unsignedInt | Number |

Primitive values must retain their FHIR type identity.

Numeric values must not be converted indiscriminately into floating-point representations if doing so loses decimal precision.

### FR-03: Complex data types

Initially supported types:

- Element
- BackboneElement
- HumanName
- Identifier
- ContactPoint
- Address
- Reference
- CodeableConcept
- Coding
- Quantity
- Range
- Period
- Extension

Complex elements must support nested elements and repeating child elements.

### FR-04: Patient resource

The implementation must support at least:

- id
- meta
- implicitRules
- language
- identifier
- active
- name
- telecom
- gender
- birthDate
- deceased[x]
- address
- maritalStatus
- multipleBirth[x]
- photo

Elements outside this subset must be preserved as opaque JSON where feasible, rather than silently discarded.

### FR-05: Observation resource

The implementation must support at least:

- id
- meta
- status
- category
- code
- subject
- encounter
- effective[x]
- issued
- performer
- value[x]
- interpretation
- note
- bodySite
- method
- specimen
- device
- referenceRange
- component

### FR-06: Choice elements

The implementation must recognize FHIR choice elements.

For example, the logical element `Observation.value[x]` has the following initial alternatives:

- valueQuantity
- valueCodeableConcept
- valueString
- valueBoolean
- valueInteger
- valueRange
- valueRatio
- valueSampledData
- valueTime
- valueDateTime
- valuePeriod

The runtime representation must retain:

- Logical element name (`value`).
- Selected FHIR type (`Quantity`, `String`, etc.).
- Selected value.

The parser must reject multiple alternatives for a single choice element.

The serializer must reconstruct the appropriate JSON property name.

### FR-07: Repeating elements

Elements with maximum cardinality greater than one must be represented as collections.

Examples:
- Patient.name
- Patient.identifier
- Observation.category
- Observation.performer

The runtime model must preserve element order.

### FR-08: Primitive element metadata

FHIR primitive elements can contain metadata in addition to their primitive values.

For example:

`birthDate` contains the primitive value.

`_birthDate` contains the element identifier and/or extensions.

The runtime model must represent these as one logical primitive element, not as unrelated properties.

The implementation must support:
- Primitive value.
- Element ID.
- Extensions.
- Primitive metadata without a primitive value.
- Repeating primitive elements with aligned value and metadata arrays.

### FR-09: Extensions

The implementation must support standard FHIR Extension structures.

An extension must contain:
- URL.
- Either a value[x] or nested extensions, subject to the applicable FHIR rules.

Support must include:
- Multiple extensions.
- Nested extensions.
- Primitive extension values.
- Complex extension values.
- Modifier extensions.

Extension URLs must be preserved exactly.

### FR-10: Resource references

The implementation must support the FHIR Reference data type.

Initially:
- reference
- type
- identifier
- display

References must remain references; the parser must not automatically resolve them to other resources.

### FR-11: Metadata-driven parsing

The parser must use metadata to determine:
- Expected element types.
- Whether an element is primitive or complex.
- Whether it is repeating.
- Whether it is a choice element.
- Which choice alternatives are permitted.

Adding another resource type must primarily involve adding metadata, rather than modifying the parser's core algorithms.

### FR-12: Serialization

The serializer must produce valid FHIR R4 JSON.

It must:
- Emit `resourceType`.
- Use correct JSON property names.
- Emit repeating elements as arrays.
- Emit choice elements using their selected type suffix.
- Handle primitive metadata using underscore-prefixed properties.
- Preserve extension structures.
- Preserve decimal precision where supported by the underlying JSON implementation.

### FR-13: Round-trip consistency

For supported resources:

`JSON → Runtime Model → JSON`

must preserve semantic equivalence.

Byte-for-byte equality is not required. JSON property ordering and insignificant formatting differences are acceptable.

## 4. Error handling

The implementation must distinguish:

1. Invalid JSON syntax.
2. Missing `resourceType`.
3. Unsupported resource type.
4. Unknown element.
5. Invalid JSON type for an element.
6. Invalid choice element.
7. Multiple alternatives selected for one choice element.
8. Invalid repeating element representation.
9. Invalid primitive value.
10. Invalid extension structure.

Errors must include:
- Error category.
- Element path, where available.
- Human-readable explanation.

The implementation must not silently convert invalid input into a different valid value.

## 5. Testing requirements

Testing must use:
- Unit tests.
- Integration tests.
- Official FHIR R4 JSON examples.
- Custom edge-case fixtures.

### Required test categories

**Resource parsing**
- Valid Patient.
- Valid Observation.
- Missing resourceType.
- Unsupported resourceType.

**Primitive types**
- All supported primitive types.
- Null values where allowed by FHIR JSON representation.
- Invalid primitive types.
- Decimal precision preservation.

**Complex types**
- Nested HumanName.
- Identifier.
- CodeableConcept.
- Quantity.
- Reference.

**Choice elements**
- Each supported Observation.value[x] alternative.
- Each supported Patient choice element.
- Invalid choice suffix.
- Multiple alternatives in the same instance.

**Repeating elements**
- Empty arrays.
- Single-element arrays.
- Multiple-element arrays.
- Order preservation.
- Repeating primitive elements.

**Extensions**
- Primitive extension.
- Complex extension.
- Nested extension.
- Modifier extension.
- Primitive metadata without a value.
- Repeating primitive values with aligned metadata.

**Serialization**
- Parse and serialize.
- Serialize and parse.
- Semantic round-trip equivalence.

### Integration tests

At least one test suite must exercise the complete public API, using realistic FHIR JSON documents rather than manually constructed internal objects.

The test suite must be executable without external network dependencies.

## 6. Non-functional requirements

### NFR-01: Language independence

The design must not assume:
- Classes and inheritance.
- Reflection.
- Attributes or annotations.
- A particular collection implementation.
- A particular JSON library.

The implementation language may influence the concrete runtime representation, but not its externally observable semantics.

### NFR-02: Extensibility

New resource and data type definitions must be addable without changing the generic parser and serializer.

### NFR-03: Determinism

Parsing the same input using the same metadata must produce equivalent runtime representations.

Serialization of equivalent runtime representations must produce semantically equivalent JSON.

### NFR-04: Maintainability

The parser, metadata definitions, runtime model and serializer must be independently testable.

### NFR-05: Dependency constraints

No dependency on existing FHIR SDKs.

A standard JSON parsing library is permitted, provided its numeric representation does not prevent the required decimal precision handling.

## 7. Out of scope

The first release must NOT implement:

- FHIR REST API.
- FHIR server.
- FHIRPath.
- Profile validation.
- StructureDefinition inheritance or differential processing.
- Terminology services.
- ValueSet expansion.
- XML serialization.
- RDF/Turtle serialization.
- Resource persistence.
- Reference resolution.
- Automatic code generation.
- Every FHIR R4 resource.

## 8. Deliverables

1. Metadata representation and initial resource definitions.
2. Generic runtime resource model.
3. JSON parser.
4. JSON serializer.
5. Error reporting mechanism.
6. Automated test suite.
7. Sample FHIR R4 documents.
8. Technical documentation explaining the runtime model and metadata format.

## 9. Acceptance criteria

The implementation is considered complete when:

- Patient and Observation examples can be parsed.
- All initially supported types are represented correctly.
- Choice elements are parsed and serialized correctly.
- Primitive metadata and extensions are preserved.
- Repeating elements retain their order and values.
- Decimal precision is not silently lost.
- Round-trip tests pass for the supported subset.
- The parser and serializer use metadata rather than resource-specific parsing logic.
- The test suite runs without an external FHIR server or network connection.