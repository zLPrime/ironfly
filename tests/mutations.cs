#!/usr/bin/env dotnet
// Checks that Firely and the HL7 validator reject what `tests/mutations.rs` breaks: `dotnet run tests/mutations.cs`.
// Firely must reject each file, and the validator must report an error where Ironfly does.
// For a file without one of its elements, both must agree with Ironfly on whether it was required.
// For one with a wrong code or reference, or all the right ones, both must agree on which are wrong.
// Prints UNSETTLED for a kind of mutation, such as `only-url`, where one doesn't, unless it is settled below.
// For a missing element or a wrong code, the kind also has its path.

#:package Hl7.Fhir.R4@6.10.0
#:include check.cs
#:include suite.cs
#:include firely-round-trip.cs
#:include run-validator.cs
#:property PublishAot=false

using System.Text.RegularExpressions;

// Each finding, settled against R4.
var settled = new HashSet<string>
{
    // "Property names SHALL be unique": https://hl7.org/fhir/R4/json.html. Both read a second `resourceType` silently.
    "duplicate-resource-type Firely",
    "duplicate-resource-type Validator",
    // Properties never have null values: https://hl7.org/fhir/R4/json.html. The validator agrees, but names no element.
    "null-resource-type Validator",
    // "String property values can never be empty": https://hl7.org/fhir/R4/json.html.
    // Firely accepts an empty base64Binary or url, and the validator an empty birthDate in a contained Patient.
    "empty-string Firely",
    "empty-string Validator",
    // Either a value or nested extensions: https://hl7.org/fhir/R4/extensibility.html#extension
    "only-url Firely",
    // A Signature needs its type, when and who: https://hl7.org/fhir/R4/datatypes.html#Signature. Firely doesn't check.
    "removed Bundle.signature.type Firely",
    "removed Bundle.signature.when Firely",
    "removed Bundle.signature.who Firely",
    "removed Patient.extension.value[x].type Firely",
    "removed Patient.extension.value[x].when Firely",
    "removed Patient.extension.value[x].who Firely",
    // "one of the Coding values SHALL be from the specified value set": https://hl7.org/fhir/R4/terminologies.html#required
    // Firely checks only elements of type code.
    "removed Condition.clinicalStatus Firely",
    "wrong-concept Firely",
    // A resource type, from a required value set: https://hl7.org/fhir/R4/capabilitystatement-definitions.html#CapabilityStatement.rest.resource.type
    // Firely checks it everywhere else.
    "wrong-code CapabilityStatement.rest.resource.type Firely",
};

var folder = Path.GetFullPath(Path.Combine(Check.Tests, "../target/mutations"));
if (Directory.Exists(folder)) Directory.Delete(folder, recursive: true);
var log = Suite.Cargo("mutations", folder);
if (!log.Contains(" passed, 0 failed"))
{
    Console.WriteLine(log);
    return 1;
}
var cases = Check.Cases(folder);
var validator = Task.Run(() => Validator.Run(folder, [.. cases.Select(c => c.File)], args.FirstOrDefault()));
var firely = cases.ToDictionary(c => c.File, c => Firely.RoundTrip(File.ReadAllBytes(Path.Combine(folder, c.File))));
if (await validator is not { } errors) return 1;
return Check.Report([.. cases.Select(c => (c.File, Findings(c.File, c.Expect)))], settled);

List<(string Key, string Text)> Findings(string file, string expect)
{
    var found = new List<(string Key, string Text)>();
    var kind = Regex.Replace(file, @"-\d+\.json$", "");
    if (kind is "removed" or "wrong-code") kind += " " + Regex.Replace(expect.Split(' ')[^1], @"\[\d+\]", "");
    // Its other errors were in the valid file too, where `tests/validator.cs` settles them: a currency, and references we don't follow.
    if (kind.StartsWith("removed"))
        return Validated(file, expect, kind, error => !error.Contains("('EUR')") && !error.StartsWith("Invalid Resource target type"));
    // Each lacks every other required element of its resource.
    if (Regex.IsMatch(kind, "^(wrong|right)-")) return Validated(file, expect, kind, error => !error.Contains("minimum required"));
    if (!firely[file].StartsWith("rejected")) found.Add(($"{kind} Firely", $"{file}: {expect}; Firely: {firely[file]}"));
    // Without a path, the whole file is wrong, so any error will do.
    var path = expect.Split(' ').ElementAtOrDefault(1) ?? "";
    var issues = errors.GetValueOrDefault(file, []);
    if (!issues.Any(e => path == "" || Check.IsAt(path, e.At, e.Text)))
        found.Add(($"{kind} Validator", $"{file}: {expect}; validator: {string.Join("; ", issues.Select(e => $"{e.At}: {e.Text}"))}"));
    return found;
}

// Where they differ from what `validate` reports. `counts` is false for an error of the validator to leave out.
List<(string Key, string Text)> Validated(string file, string expect, string kind, Func<string, bool> counts)
{
    var found = new List<(string Key, string Text)>();
    var ours = Firely.Invalid(expect);
    var theirs = Firely.Invalid(File.ReadAllBytes(Path.Combine(folder, file)))
        .Where(error => kind.StartsWith("removed") || !error.StartsWith("MISSING_ELEMENT")).ToList();
    if (!ours.SequenceEqual(theirs)) found.Add(($"{kind} Firely", $"{file}: {expect}; Firely: {string.Join(", ", theirs)}"));
    var issues = errors.GetValueOrDefault(file, []).Where(e => Validator.IsOurs(e) && counts(e.Text)).ToList();
    if (expect == "ok" ? issues.Count > 0 : issues.Count == 0 || !issues.All(e => Validator.Reports(e, expect)))
        found.Add(($"{kind} Validator", $"{file}: {expect}; validator: {string.Join("; ", issues.Select(e => $"{e.At}: {e.Text}"))}"));
    return found;
}
