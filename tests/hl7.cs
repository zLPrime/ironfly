#!/usr/bin/env dotnet
// Runs every R4 JSON file of HL7's test cases for validators through Ironfly and Firely: `dotnet run tests/hl7.cs`.
// Downloads them into target the first time, 419 MB, and checks their hash.
// Compares both with what the HL7 validator found, which the test cases record, so it needs no Java.
// Many files are broken on purpose. Prints UNSETTLED for one that Ironfly treats differently, unless it is settled below.

#:package Hl7.Fhir.R4@6.10.0
#:include check.cs
#:include suite.cs
#:include firely-round-trip.cs
#:property PublishAot=false

using System.IO.Compression;
using System.Text.Json;
using System.Text.RegularExpressions;

// Each finding, settled against R4.
var settled = new HashSet<string>
{
    // Not resources, so they have no resourceType: one of a logical model, and one holding a SMART Health Card's JWT.
    // https://hl7.org/fhir/R4/json.html#resources
    "json-prop-key.json MISSING_RESOURCE_TYPE",
    // A pattern to compare resources with, where `$instant$` stands for any instant, not a resource itself.
    "matchetype/matchetype-pattern.json INVALID_PRIMITIVE ValueSet.expansion.timestamp",
    // It starts with a byte order mark, which JSON must not. A parser may ignore it, but we never silently drop input:
    // https://www.rfc-editor.org/rfc/rfc8259#section-8.1
    "shc-bundle.json MALFORMED_JSON",
    // The validator reports the attachment that holds the data.
    "base64-ws/r4-bad-char.json INVALID_PRIMITIVE Parameters.parameter[0].value[x].data",
    "base64-ws/r4-bad-padding.json INVALID_PRIMITIVE Parameters.parameter[0].value[x].data",
    "parameters-attachment.json INVALID_PRIMITIVE Parameters.parameter[0].value[x].data",
    // An id is a plain string, with no extensions: https://hl7.org/fhir/R4/resource.profile.json
    // The validator agrees, but reports the id, not `_id`.
    "patient-id-extensions.json Firely",
    "patient-id-extensions.json UNKNOWN_ELEMENT Patient._id",
    // A uri is any URI reference. R4 asks only that a UUID in it is in lower case: https://hl7.org/fhir/R4/datatypes.html#uri
    // So anything may follow a UUID, such as a fragment, and only the types `uuid` and `oid` have a format.
    "bundle-urn.json Firely",
    "questionnaire/brianpos/url-value-qr.json Firely",
    "questionnaire/brianpos/url-value-qr.json Validator",
    "vs-canonical-urn-bad.json Firely",
    "vs-canonical-urn-bad.json Validator",
    // Whitespace in base64 is significant: https://hl7.org/fhir/R4/json.html#primitive
    "base64-ws/r4-linebreaks.json Firely",
    "base64-ws/r4-spaces.json Firely",
    "base64-ws/r4-wrong-hash.json Firely",
    "base64-ws/r4-wrong-size.json Firely",
    // "Primitive types other than string SHALL NOT have leading or trailing whitespace". R4's regex allows it,
    // but the regexes are "informative, not normative": https://hl7.org/fhir/R4/datatypes.html#representations
    "base64-ws/r4-spaces.json INVALID_PRIMITIVE Parameters.parameter[0].value[x].data",
    // A resource with only resourceType. Neither needs any elements: https://hl7.org/fhir/R4/patient.html#resource,
    // https://hl7.org/fhir/R4/parameters.html#resource
    "matchetype/list-single-missing.json Firely",
    "params-empty.json Firely",
    // Rules about a div's XHTML are invariants, which are validation: https://hl7.org/fhir/R4/narrative.html#Narrative
    "bundle-resolve-deep.json Firely",
    "clinical-profiles/ips-nz-document.json Firely",
    "ips-htmlrefs-backwards.json Firely",
    "ips-htmlrefs-forwards.json Firely",
    "pat-security-bad-xhtml.json Firely",
    "vs-expansion.json Firely",
    // R4 lists the licences itself, without CC-BY-SA-3.0-IGO: https://hl7.org/fhir/R4/valueset-spdx-license.html. Firely agrees.
    "ig-spdx.json INVALID_CODE ImplementationGuide.license",
};

var zip = await Suite.Download("https://github.com/FHIR/fhir-test-cases/releases/download/1.9.1/testcases.zip",
    "0386e33bdf304b1ceba6aa2cb7df31b0b0b07a72cdf184110b9a59afc7c8628b", "fhir-test-cases/testcases.zip");
if (zip is null) return 1;
using var archive = ZipFile.OpenRead(zip);
var folder = Path.ChangeExtension(zip, null);
if (Directory.Exists(folder)) Directory.Delete(folder, recursive: true);

// Each file, and the errors the validator found in it. Several tests can share a file.
using var manifest = JsonDocument.Parse(Open("manifest.json")!);
var tests = manifest.RootElement.GetProperty("suites").EnumerateArray()
    .SelectMany(suite => suite.GetProperty("suites").EnumerateArray())
    .Where(suite => suite.GetProperty("version").GetString() == "4.0")
    .SelectMany(suite => suite.GetProperty("tests").EnumerateArray())
    .Where(test => test.GetProperty("file").GetString()!.EndsWith(".json"))
    .GroupBy(test => test.GetProperty("file").GetString()!, Errors)
    .OrderBy(test => test.Key, StringComparer.Ordinal)
    .Where(test => Unzip(test.Key))
    .ToList();

if (Suite.Failures(folder) is not { } ironfly) return 1;
return Check.Report([.. tests.Select(test => (test.Key, Findings(test.Key, [.. test.SelectMany(errors => errors)])))], settled);

List<(string Key, string Text)> Findings(string file, List<(string At, string Text)> validator)
{
    var found = new List<(string Key, string Text)>();
    var why = ironfly.GetValueOrDefault(file, "ok");
    var json = File.ReadAllBytes(Path.Combine(folder, file));
    var ours = Regex.Match(why, "^expected ok, got (.*?): ");
    // Ironfly read a file with only errors of `validate`.
    var invalid = ours.Success && Check.Parses(ours.Groups[1].Value) ? ours.Groups[1].Value : "";
    if (invalid != "")
    {
        ours = Match.Empty;
        why = "ok";
        found.AddRange(invalid.Split(", ").Where(error => !validator.Any(e => Check.IsAt(error.Split(' ')[1], e.At, e.Text)))
            .Select(error => ($"{file} {error}", "not reported by the validator")));
    }
    if (why != "ok" && !ours.Success) found.Add(($"{file} Ironfly", why));

    var firely = Firely.RoundTrip(json);
    if (firely.StartsWith("rejected") != ours.Success || firely.StartsWith("changed"))
        found.Add(($"{file} Firely", $"Ironfly: {why}; Firely: {firely}"));

    if (!ours.Success && !Firely.Invalid(invalid).SequenceEqual(Firely.Invalid(json)))
        found.Add(($"{file} validate", $"Ironfly: {invalid}; Firely: {string.Join(", ", Firely.Invalid(json))}"));
    if (!ours.Success)
        found.AddRange(validator.Where(e => Check.Structural.IsMatch(e.Text)).Select(e => ($"{file} Validator", $"{e.At}: {e.Text}")));
    foreach (var error in ours.Success ? ours.Groups[1].Value.Split(", ") : [])
    {
        // Without a path, the whole file is wrong, so any error will do.
        var path = error.Split(' ')[1];
        if (!validator.Any(e => path == "" || Check.IsAt(path, e.At, e.Text)))
            found.Add(($"{file} {error.Trim()}", "not reported by the validator"));
    }
    return found;
}

// The outcome is in the manifest, or in a file it names.
List<(string At, string Text)> Errors(JsonElement test)
{
    if (!test.TryGetProperty("java", out var java)) return [];
    if (java.ValueKind == JsonValueKind.String)
    {
        if (Open($"outcomes/{java.GetString()}") is not { } file) return [];
        using var recorded = JsonDocument.Parse(file);
        java = recorded.RootElement.Clone();
    }
    else if (java.TryGetProperty("outcome", out var outcome)) java = outcome;
    if (!java.TryGetProperty("issue", out var issues)) return [];
    return [.. issues.EnumerateArray()
        .Where(issue => issue.GetProperty("severity").GetString() is "error" or "fatal")
        .Select(issue => (
            issue.TryGetProperty("expression", out var at) ? at[0].GetString()! : "",
            issue.GetProperty("details").GetProperty("text").GetString()!))];
}

Stream? Open(string name) => archive.GetEntry($"fhir-test-cases/validator/{name}")?.Open();

// False for a file the manifest names but the zip doesn't have.
bool Unzip(string file)
{
    var path = Path.Combine(folder, file);
    if (archive.GetEntry($"fhir-test-cases/validator/{file}") is not { } entry) return false;
    Directory.CreateDirectory(Path.GetDirectoryName(path)!);
    entry.ExtractToFile(path, overwrite: true);
    return true;
}
