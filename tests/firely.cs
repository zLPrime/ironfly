#!/usr/bin/env dotnet
// Round-trips the test files through the Firely SDK: `dotnet run tests/firely.cs`.
// Prints what Firely did with each file, and DIFF for a disagreement not settled below.

#:package Hl7.Fhir.R4@6.10.0
#:include check.cs
#:include firely-round-trip.cs
#:property PublishAot=false

// Firely disagrees, but R4 agrees with us.
var settled = new HashSet<string>
{
    // A Patient needs no elements: https://hl7.org/fhir/R4/patient.html#resource
    "patient/minimal.json",
    // An Observation with only resourceType lacks required elements, which is validation: https://hl7.org/fhir/R4/validation.html
    "observation/missing-required.json",
    // Whitespace is significant: https://hl7.org/fhir/R4/json.html#primitive
    "primitive/base64-binary.json",
    // Exponents are allowed: https://hl7.org/fhir/R4/datatypes.html#decimal
    "primitive/decimal.json",
    "official/observation-decimal.json",
    // A choice is a single element: https://hl7.org/fhir/R4/formats.html#choice
    "invalid/value-and-other-metadata.json",
    // Nulls fill out both arrays: https://hl7.org/fhir/R4/json.html#primitive
    "invalid/metadata-length.json",
    // A null marks an item with no value, or no metadata: https://hl7.org/fhir/R4/json.html#primitive
    "metadata/array-null-value.json",
    "metadata/array-null-metadata.json",
    // An id is a plain string, with no extensions: https://hl7.org/fhir/R4/resource.profile.json
    "invalid/metadata-on-id.json",
    // So is an extension's url: https://hl7.org/fhir/R4/extension.profile.json
    "invalid/metadata-on-url.json",
    // An xhtml div has no extensions either, and R4's JSON schema has no `_div`: https://hl7.org/fhir/R4/xhtml.profile.json
    "invalid/metadata-on-div.json",
    // Seconds must be provided: https://hl7.org/fhir/R4/datatypes.html#time
    "invalid/time-no-seconds.json",
    // A URI has no spaces: https://hl7.org/fhir/R4/datatypes.html#uri
    "invalid/uri-space.json",
    "invalid/url-space.json",
    "invalid/canonical-space.json",
    // Either a value or nested extensions: https://hl7.org/fhir/R4/extensibility.html#extension
    "invalid/extension-no-content.json",
    "invalid/extension-value-and-nested.json",
};

var files = Check.Cases()
    .Select(c => (c.File, Disagreement(c.File, c.Expect)))
    .ToList();
return Check.Report(files, settled);

static List<(string Key, string Text)> Disagreement(string file, string expect)
{
    var got = Firely.RoundTrip(File.ReadAllBytes(Path.Combine(Check.Corpus, file)));
    var agrees = expect == "ok" ? got == "ok" : got.StartsWith("rejected");
    return agrees ? [] : [(file, $"expected {expect}, got {got}")];
}
