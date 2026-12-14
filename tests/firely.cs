#!/usr/bin/env dotnet
// Round-trips the test files through the Firely SDK: `dotnet run tests/firely.cs`.
// Prints what Firely did with each file, and DIFF for a disagreement not settled below.

#:package Hl7.Fhir.R4@6.10.0
#:include check.cs
#:property PublishAot=false

using System.Text.Json;
using Hl7.Fhir.Serialization;

// Firely disagrees, but R4 agrees with us.
var settled = new HashSet<string>
{
    // A Patient needs no elements: https://hl7.org/fhir/R4/patient.html#resource
    "patient/minimal.json",
    // Cardinality is part of validation: https://hl7.org/fhir/R4/validation.html
    "patient/missing-required.json",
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
    var got = RoundTrip(File.ReadAllBytes(Path.Combine(Check.Corpus, file)));
    var agrees = expect == "ok" ? got == "ok" : got.StartsWith("rejected");
    return agrees ? [] : [(file, $"expected {expect}, got {got}")];
}

static string RoundTrip(byte[] json)
{
    try
    {
        // Our nesting limit; the default is 64.
        var reader = new Utf8JsonReader(json, new JsonReaderOptions { MaxDepth = 100 });
        if (!FhirJsonDeserializer.STRICT.TryDeserializeResource(ref reader, out var resource, out var issues))
            return "rejected: " + string.Join(" ", issues.Select(i => i.Message));
        reader.Read(); // Throws if anything follows the resource.

        using var output = new MemoryStream();
        using (var writer = new Utf8JsonWriter(output))
            FhirJsonSerializer.Default.Serialize(resource!, writer, null);

        var options = new JsonDocumentOptions { MaxDepth = 100 };
        using var before = JsonDocument.Parse(json, options);
        using var after = JsonDocument.Parse(output.ToArray(), options);
        return Same(before.RootElement, after.RootElement) ? "ok" : $"changed: {after.RootElement}";
    }
    // Firely can't make a resource of an abstract type, such as DomainResource.
    catch (Exception e) when (e is JsonException or InvalidOperationException or NotSupportedException)
    {
        return "rejected: " + e.Message;
    }
}

// Ignores property order and whitespace, but not number text.
static bool Same(JsonElement a, JsonElement b) =>
    a.ValueKind == b.ValueKind && a.ValueKind switch
    {
        JsonValueKind.Object => a.GetPropertyCount() == b.GetPropertyCount()
            && a.EnumerateObject().All(p => b.TryGetProperty(p.Name, out var v) && Same(p.Value, v)),
        JsonValueKind.Array => a.GetArrayLength() == b.GetArrayLength()
            && a.EnumerateArray().Zip(b.EnumerateArray(), Same).All(same => same),
        JsonValueKind.String => a.GetString() == b.GetString(),
        _ => a.GetRawText() == b.GetRawText(),
    };
