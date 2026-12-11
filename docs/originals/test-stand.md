# Automated Test Stand for a Generic FHIR R4 Parser

## 1. Purpose

Build a language-independent automated test stand for developing and verifying a generic FHIR R4 JSON parser and serializer.

The test stand must make it possible to:

- Run the same test corpus against the implementation under development and independent FHIR implementations.
- Compare parsed resources using a common, implementation-neutral representation.
- Verify parsing, serialization, round-tripping, and selected FHIR structural rules.
- Detect regressions automatically.
- Distinguish parser defects from differences in validation strictness or implementation behaviour.

The initial target is **FHIR R4 4.0.1, JSON only**.

The test stand is a separate project from the parser itself. It must not depend on the implementation language or internal object model of the system being tested.

## 2. Oracle strategy

Use several independent sources of truth. No single library should be treated as an infallible oracle.

| Oracle | Role | What it verifies |
|---|---|---|
| HL7 FHIR R4 specification | Normative authority | Element definitions, types, cardinalities, choice elements, primitive representation |
| HL7 FHIR R4 examples and definitions | Reference data | Realistic examples and machine-readable definitions |
| Firely .NET SDK | Independent implementation | JSON parsing, serialization, resource structure |
| HAPI FHIR | Independent implementation | JSON parsing, serialization, resource structure |
| HL7 FHIR Validator | Conformance checker | Structural and FHIR conformance errors |
| HL7 shared test cases | Additional fixtures | Existing test inputs and implementation edge cases |

### 2.1 Primary references

- FHIR R4 specification: https://hl7.org/fhir/R4/
- FHIR R4 downloads: https://hl7.org/fhir/R4/downloads.html
- FHIR R4 JSON examples: https://hl7.org/fhir/R4/examples-json.zip
- FHIR R4 definitions: https://hl7.org/fhir/R4/definitions.json.zip
- HL7 shared test cases: https://github.com/FHIR/fhir-test-cases
- Official FHIR validator: https://hl7.org/fhir/validator/

The R4 downloads page provides JSON examples, definitions, and access to the official validator. The definitions are particularly important for metadata-driven implementation, but they do not contain every rule needed to establish complete resource validity. The specification remains authoritative.

### 2.2 Independent implementations

**Firely .NET SDK**

- Source: https://github.com/FirelyTeam/firely-net-sdk
- Documentation: https://docs.fire.ly/projects/Firely-NET-SDK/en/sdk6/

Use the R4-specific SDK package and confirm that the selected SDK version targets FHIR R4 rather than R4B or R5.

Firely provides JSON parsers and serializers and can serve as the first independent implementation oracle.

**HAPI FHIR**

- Source: https://github.com/hapifhir/hapi-fhir
- Parser documentation: https://hapifhir.io/hapi-fhir/docs/model/parsers.html

Use an R4 configuration. HAPI provides a second implementation in a different language and with a different internal model.

Neither implementation is the normative definition of FHIR. Differences must be investigated against the specification.

## 3. Architecture

The test stand consists of five logical components:

1. Test corpus
2. Test runner
3. Implementation adapters
4. Normalization and comparison engine
5. Result reporter

```text
                    Test Corpus
                         |
                         v
                     Test Runner
                         |
           +-------------+-------------+
           |             |             |
           v             v             v
      Candidate       Firely          HAPI
      Adapter         Adapter        Adapter
           |             |             |
           +-------------+-------------+
                         |
                         v
                 Normalization Engine
                         |
                         v
                  Comparison Engine
                         |
             +-----------+-----------+
             |           |           |
             v           v           v
          Expected    Differential   HL7 Validator
          Results     Comparison      Results
             |           |           |
             +-----------+-----------+
                         |
                         v
                   Test Report
```

The architecture must support adding another implementation without changing the test runner or the corpus format.

## 4. Common adapter contract

Every implementation must be accessible through a small adapter with the same logical operations.

The adapter may be a command-line process, local service, or language-specific test executable. A command-line process is recommended for the first version because it keeps the integration simple and reproducible.

### 4.1 Required operations

| Operation | Input | Output |
|---|---|---|
| `parse` | FHIR JSON resource | Normalized representation |
| `serialize` | Normalized representation | FHIR JSON resource |
| `roundtrip` | FHIR JSON resource | Serialized JSON after parse and serialize |
| `validate` | FHIR JSON resource | Validation outcome, if supported |

The candidate implementation must support all operations relevant to the current phase. Reference adapters may expose only the operations their libraries support.

### 4.2 Example adapter invocation

```text
adapter parse input.json
adapter serialize normalized.json
adapter roundtrip input.json
```

The exact command-line syntax may differ between adapters, but the input and output data contracts must remain consistent.

### 4.3 Output envelope

Each operation should return a machine-readable result.

Successful parse:

```json
{
  "status": "success",
  "result": {
    "resourceType": "Patient",
    "elements": []
  }
}
```

Failed parse:

```json
{
  "status": "error",
  "error": {
    "category": "INVALID_CHOICE",
    "path": "Observation.value[x]",
    "message": "More than one choice alternative was supplied."
  }
}
```

The error categories are part of the test stand's contract, not requirements that every external implementation must use identical error messages for.

Do not compare error message text across implementations. Compare error categories and observable behaviour where possible.

## 5. Normalized resource representation

The test stand must compare semantic structures rather than implementation-specific object graphs.

Define a canonical normalized representation containing:

- Resource type.
- Element name and path.
- FHIR type.
- Primitive value.
- Complex child elements.
- Repeating element order.
- Selected choice alternative.
- Primitive element metadata.
- Extensions and modifier extensions.
- Reference values.
- Unknown or unrecognized data, where the implementation exposes it.

Example:

```json
{
  "resourceType": "Observation",
  "elements": [
    {
      "name": "status",
      "type": "code",
      "value": "final"
    },
    {
      "name": "value[x]",
      "type": "Quantity",
      "choice": "valueQuantity",
      "children": [
        {
          "name": "value",
          "type": "decimal",
          "value": "75.50"
        },
        {
          "name": "unit",
          "type": "string",
          "value": "kg"
        }
      ]
    }
  ]
}
```

This is an illustrative test-stand format, not a FHIR JSON serialization format.

### 5.1 Normalization rules

- Compare resource and element names exactly.
- Compare FHIR types exactly.
- Preserve repeating element order.
- Preserve the selected choice alternative.
- Compare primitive values according to their FHIR type.
- Preserve decimal lexical representation when the parser exposes it.
- Compare extension URLs and nested extension structure.
- Distinguish absent elements from present elements with null-like or metadata-only representations.
- Do not compare implementation-specific class names, property names, or memory layout.

If a particular implementation cannot expose a feature, mark that comparison as unsupported rather than silently treating it as equal.

## 6. Test corpus

The corpus must be independent of the implementation source code.

Recommended directory structure:

```text
test-stand/
  adapters/
    candidate/
    firely/
    hapi/
    hl7-validator/

  corpus/
    valid/
      patient/
      observation/
      datatypes/
      choice-elements/
      repeating-elements/
      primitive-metadata/
      extensions/
      references/

    invalid/
      malformed-json/
      missing-resource-type/
      unknown-resource-type/
      invalid-element-type/
      invalid-choice/
      invalid-cardinality/
      invalid-extension/

    roundtrip/
      patient/
      observation/
      decimals/
      primitive-metadata/
      extensions/

  expected/
    normalized/
    errors/
    validation/

  reports/
  configuration/
```

Every fixture must have a stable identifier and a short description of what it tests.

Example fixture metadata:

```json
{
  "id": "observation-value-quantity-001",
  "description": "Observation with a Quantity choice value",
  "input": "valid/observation/value-quantity.json",
  "expected": {
    "parse": "success",
    "roundtrip": "semantic-equivalence"
  },
  "oracles": [
    "firely",
    "hapi",
    "hl7-validator"
  ]
}
```

## 7. Initial test coverage

The initial corpus should focus on the parser's agreed scope: Patient, Observation, and their selected supporting data types.

### 7.1 Basic resource parsing

- Patient with only `resourceType`.
- Patient with `id`.
- Patient with `active`.
- Patient with identifiers.
- Patient with names.
- Patient with addresses.
- Observation with status.
- Observation with subject reference.
- Observation with code and category.

### 7.2 Choice elements

Test at least:

- `Observation.valueString`
- `Observation.valueQuantity`
- `Observation.valueBoolean`
- `Observation.effectiveDateTime`
- `Observation.effectivePeriod`
- `Patient.deceasedBoolean`
- `Patient.deceasedDateTime`
- `Patient.multipleBirthBoolean`
- `Patient.multipleBirthInteger`

Verify that:

- The JSON property suffix is resolved to the correct FHIR type.
- The normalized representation retains the logical choice element and selected alternative.
- Serialization reconstructs the correct JSON property name.
- Supplying multiple alternatives is rejected where the FHIR rules prohibit it.
- An unsupported alternative is not silently interpreted as another type.

### 7.3 Repeating elements

Test:

- Multiple identifiers.
- Multiple names.
- Multiple given names.
- Multiple telecom entries.
- Multiple extensions.
- Multiple Observation categories.

Verify both collection contents and order.

### 7.4 Primitive metadata

Test:

- `birthDate` with a value.
- `_birthDate` with an extension.
- A metadata-only primitive.
- Repeating primitive values with aligned metadata arrays.
- Null placeholders in repeating primitive arrays.

For example:

```json
{
  "resourceType": "Patient",
  "name": [
    {
      "given": ["John", null, "William"],
      "_given": [
        null,
        {
          "extension": [
            {
              "url": "http://example.org/fhir/StructureDefinition/example",
              "valueString": "metadata-only"
            }
          ]
        },
        null
      ]
    }
  ]
}
```

The test must verify that primitive values and metadata remain aligned during parsing and serialization.

### 7.5 Extensions

Test:

- Extension with a primitive value.
- Extension with a complex value.
- Nested extensions.
- Multiple extensions on one element.
- Modifier extensions.
- Extension-only primitive metadata.

Verify the extension URL, value type, nested structure, and ordering.

### 7.6 Decimal handling

Include decimal values such as:

- `75`
- `75.5`
- `75.50`
- `0.001`
- Negative values where permitted by the relevant type.

The test stand should detect whether a parser loses lexical precision or changes numeric values. Decide explicitly whether lexical preservation is a requirement of the candidate parser.

Do not assume that a normal JSON number representation preserves trailing zeros.

## 8. Test execution modes

Implement three separate execution modes.

### 8.1 Golden tests

Input fixture → candidate implementation → expected result.

These tests are deterministic and form the main regression suite.

Use them for:

- Known valid resources.
- Known invalid inputs.
- Expected normalized trees.
- Expected error categories.
- Round-trip expectations.

Golden tests must not depend on Firely or HAPI being installed or available.

### 8.2 Differential tests

Input fixture → candidate, Firely, and HAPI → normalized results → comparison.

For every fixture:

1. Run each available parser.
2. Record success or failure.
3. Normalize successful results.
4. Compare semantic structures.
5. Record disagreements.
6. Mark cases requiring specification review.

A disagreement is not automatically a candidate failure. It is a signal to investigate.

### 8.3 Conformance tests

Input fixture → HL7 FHIR Validator → validation result.

Use the validator to distinguish structurally parseable JSON from resources that satisfy FHIR conformance rules.

Keep parser acceptance and conformance validation separate. A parser may be able to represent a resource that the validator reports as invalid.

## 9. Round-trip testing

Round-trip tests are essential.

For each valid fixture:

```text
FHIR JSON
   |
   v
Candidate parser
   |
   v
Candidate generic model
   |
   v
Candidate serializer
   |
   v
Serialized JSON
   |
   v
Candidate parser again
   |
   v
Normalized semantic comparison
```

The primary requirement is semantic equivalence, not byte-for-byte JSON equality.

JSON property ordering and insignificant formatting differences should not cause failures.

However, round-trip tests must detect loss of meaningful information, including:

- Choice element type.
- Primitive metadata.
- Extensions.
- Repeating element order.
- Reference values.
- Decimal values and any explicitly required lexical preservation.
- Unknown elements, if preservation is part of the candidate's declared behaviour.

Also run cross-implementation round trips where practical:

- Parse with Firely, serialize with Firely.
- Parse with HAPI, serialize with HAPI.
- Parse with candidate, serialize with candidate.

Cross-library model conversion is optional in the first milestone. It can be added later if the adapters can reliably export the normalized representation.

## 10. Error testing

Invalid fixtures should test predictable error categories rather than exact error messages.

Initial categories:

| Category | Example |
|---|---|
| `MALFORMED_JSON` | Invalid JSON syntax |
| `MISSING_RESOURCE_TYPE` | No `resourceType` |
| `UNKNOWN_RESOURCE_TYPE` | Unrecognized resource type |
| `UNKNOWN_ELEMENT` | Element not defined for the resource |
| `INVALID_TYPE` | String supplied where a complex object is expected |
| `INVALID_CHOICE` | Invalid or conflicting choice alternatives |
| `INVALID_CARDINALITY` | Array supplied for a non-repeating element |
| `INVALID_PRIMITIVE` | Invalid primitive representation |
| `INVALID_EXTENSION` | Malformed extension structure |

For each invalid fixture, define the expected candidate behaviour.

Do not require Firely, HAPI, and the candidate to reject every malformed input in exactly the same way. Their parser strictness and recovery behaviour may differ.

## 11. Result reporting

Produce both machine-readable and human-readable reports.

### 11.1 Machine-readable report

JSON output should include:

- Test ID.
- Fixture path.
- Implementation name and version.
- Operation.
- Status.
- Error category, if any.
- Normalized output reference or content.
- Comparison result.
- Execution duration.

Example:

```json
{
  "testId": "observation-value-quantity-001",
  "operation": "parse",
  "results": {
    "candidate": "success",
    "firely": "success",
    "hapi": "success"
  },
  "comparison": {
    "status": "equal"
  }
}
```

### 11.2 Human-readable report

The report should summarize:

- Total tests.
- Passed tests.
- Failed tests.
- Skipped tests.
- Unsupported oracle operations.
- Differential disagreements.
- Round-trip failures.
- Validator errors and warnings.
- Regressions compared with the previous run.

Failures should link to the fixture and show the smallest useful structural difference.

For example:

```text
Test: observation-value-quantity-001

Path: Observation.value[x]
Candidate: Quantity
Firely:    Quantity
HAPI:      Quantity

Path: Observation.value[x].value
Candidate: 75.5
Firely:    75.50
HAPI:      75.5

Result: REVIEW REQUIRED
Reason: Decimal lexical representation differs.
```

## 12. Automation and CI

The test stand must run without manual interaction.

Recommended pipeline:

1. Check out candidate source and test corpus.
2. Build the candidate adapter.
3. Run golden tests.
4. Run candidate round-trip tests.
5. Run differential tests against available reference adapters.
6. Run HL7 validator tests.
7. Generate reports.
8. Fail the pipeline on candidate regressions or failed mandatory tests.

External oracle versions must be pinned. Do not silently update Firely, HAPI, or the validator during ordinary test runs.

A separate maintenance job may check for newer versions and report whether an upgrade is advisable.

### 12.1 Offline and online execution

The core suite should work offline after dependencies and test data have been downloaded.

The test stand must not require a live FHIR server or network connection to execute parser tests.

## 13. Test case governance

Every test must have a clear source and purpose.

Classify fixtures as:

- `SPEC`: derived from a normative FHIR rule.
- `HL7_EXAMPLE`: taken from an official FHIR example.
- `HL7_TEST_CASE`: taken from the shared test-case collection.
- `FIREFLY`: added based on observed Firely behaviour.
- `HAPI`: added based on observed HAPI behaviour.
- `CUSTOM`: created to cover a project-specific edge case.

Each fixture should record:

- Unique ID.
- Source URL or specification reference.
- FHIR release.
- Expected behaviour.
- Reason for inclusion.
- Whether it is normative or implementation-specific.

When an oracle disagreement is found, create a separate investigation record. Do not change expected results merely to make all implementations agree.

The specification takes precedence over implementation behaviour.

## 14. Development milestones

### Milestone 1 — Test stand skeleton

- Define the adapter contract.
- Implement the test runner.
- Define the fixture metadata format.
- Implement JSON result reporting.
- Add one candidate adapter.
- Run a few basic Patient fixtures.

**Acceptance:** A single command executes the candidate parser against a fixture directory and produces a machine-readable report.

### Milestone 2 — Independent parser oracles

- Implement Firely adapter.
- Implement HAPI adapter.
- Normalize their outputs.
- Add differential comparison.

**Acceptance:** The same valid Patient and Observation fixtures can be parsed and compared across all three implementations.

### Milestone 3 — Official reference data

- Download and pin FHIR R4 JSON examples.
- Download and pin R4 definitions.
- Import relevant shared test cases.
- Record fixture provenance.

**Acceptance:** The corpus includes official examples and a documented subset of shared test cases.

### Milestone 4 — Semantic edge cases

- Add choice-element tests.
- Add repeating primitive metadata tests.
- Add extension tests.
- Add decimal tests.
- Add malformed-input tests.

**Acceptance:** The test stand detects loss or corruption of the FHIR-specific structures in scope.

### Milestone 5 — Validator integration

- Add the official HL7 validator adapter.
- Record errors, warnings, and information messages.
- Keep validation outcomes separate from parser outcomes.

**Acceptance:** The same fixtures can be evaluated independently for parsing and conformance.

### Milestone 6 — Continuous integration

- Pin oracle versions.
- Add automated execution.
- Store machine-readable reports.
- Fail on mandatory regression tests.

**Acceptance:** Every candidate change can be tested automatically without manual oracle comparison.

## 15. Explicit non-goals

The first version of the test stand does not need:

- A FHIR server.
- HTTP client or REST API testing.
- XML parsing.
- FHIRPath evaluation.
- Full profile validation by the candidate.
- Terminology service integration.
- Reference resolution.
- Testing every FHIR R4 resource.
- Benchmarking or load testing.

These can be added as separate suites when the parser implementation expands.

## 16. Definition of done

The automated test stand is ready for regular development when:

1. A single command runs the complete mandatory suite.
2. The candidate implementation is tested independently of its internal model.
3. Firely and HAPI can be invoked as separate parser oracles.
4. Results are normalized into a common representation.
5. Golden, differential, and round-trip tests are supported.
6. The official HL7 validator is integrated as a separate conformance oracle.
7. Every fixture has provenance and a documented expected outcome.
8. Failures are reproducible and provide structural diagnostics.
9. Oracle versions and FHIR release are pinned.
10. The suite runs in CI without a live FHIR server.

**Guiding principle:** The candidate parser should be judged against FHIR R4 semantics, not against the internal design or quirks of any particular library. Independent implementations are there to expose mistakes and ambiguities; the specification resolves them.