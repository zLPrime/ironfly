#!/usr/bin/env dotnet
// Asks tx.fhir.org about every code in the official R4 examples and in tests/terminology: `dotnet run tests/terminology.cs`.
// Then compares what `validate_with` reports, given its answers, with the HL7 validator, which asks the same server.
// Run `tests/examples.cs` first: it downloads the examples. Prints UNSETTLED for a difference, unless it is settled below.
// CI doesn't run it: it needs the network, and the server's answers change with each version of LOINC and the like.
// `target/terminology` keeps the answers. Delete it to ask again.

#:property PublishAot=false
#:include check.cs
#:include suite.cs
#:include run-validator.cs

using System.Net.Http.Headers;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

const string Server = "https://tx.fhir.org/r4";

// Each difference, settled against R4. A key names the file and the error that only one of them reports.
var settled = new HashSet<string>
{
    // R4 names version 4.0.1 of LOINC's value set, but that is the version of FHIR. So the validator doesn't find it, and checks nothing.
    // https://hl7.org/fhir/R4/molecularsequence-definitions.html#MolecularSequence.structureVariant.variantType
    "concept-not-a-code.json INVALID_CODE MolecularSequence.structureVariant[0].variantType",
    "concept-outside.json INVALID_CODE MolecularSequence.structureVariant[0].variantType",
    "concept-other-system.json UNCHECKED_CODE MolecularSequence.structureVariant[0].variantType.coding[1]",
    // A Duration is a Quantity, so its code is one of its system: https://hl7.org/fhir/R4/datatypes.html#Duration
    // The validator doesn't look.
    "duration.json INVALID_CODE Encounter.length",
    // "codes in this element SHALL be from the specified value set", and there is none:
    // https://hl7.org/fhir/R4/terminologies.html#required
    "mime-type-only-extension.json Terminology_TX_Code_ValueSet_MISSING Patient.photo[0].contentType",
    // `"xml", "json" and "ttl" are allowed`: https://hl7.org/fhir/R4/datatypes-definitions.html#Signature.targetFormat
    // The validator knows it only for `CapabilityStatement.format`.
    "signature-format.json UNABLE_TO_INFER_CODESYSTEM Bundle.signature.targetFormat",
    "signature-format.json Terminology_TX_NoValid_16 Bundle.signature.targetFormat",
    // Without a binding, or with one that is only an example, the validator doesn't say that nobody knows the code system.
    // R4 leaves that open. We report it everywhere: docs/spec.md#terminology
    "UNCHECKED_CODE of a Coding alone",
    // A URI may be relative: https://www.rfc-editor.org/rfc/rfc3986#section-4.1. The server agrees, but the validator doesn't ask it.
    "contract-example.json Unknown_Code_in Contract.term[0].asset[0].type[0].coding[0].code",
    "contract-example-ins-policy.json Unknown_Code_in Contract.term[0].asset[0].type[0].coding[0].code",
};

var target = Path.GetFullPath(Path.Combine(Check.Tests, "../target"));
var kept = Path.Combine(target, "terminology", "answers.txt");
Directory.CreateDirectory(Path.GetDirectoryName(kept)!);
// Each question, such as `\thttp://loinc.org\t\t29463-7`, and `valid`, `invalid` or `unknown`.
var answers = File.Exists(kept)
    ? File.ReadLines(kept).Select(line => line.Split('\t', 2)).ToDictionary(line => line[1], line => line[0])
    : [];

string[] folders = [Path.Combine(Check.Tests, "terminology"), Path.Combine(target, "r4/examples-json")];
// Each file's questions.
var asked = folders.ToDictionary(folder => folder, folder => Lines("--questions", folder).Select(line => line.Split('\t', 2)).ToLookup(line => line[0], line => line[1]));
var questions = asked.Values.SelectMany(files => files.SelectMany(file => file)).ToHashSet();
await Ask([.. questions.Where(question => !answers.ContainsKey(question))]);
File.WriteAllLines(kept, answers.Select(answer => $"{answer.Value}\t{answer.Key}").Order(StringComparer.Ordinal));
Console.WriteLine($"{questions.Count} questions: "
    + string.Join(", ", questions.CountBy(question => answers[question]).Select(count => $"{count.Value} {count.Key}")));

var results = new List<(string File, List<(string Key, string Text)> Found)>();
foreach (var folder in folders)
{
    var ours = Lines("--answers", kept, folder).Select(line => line.Split(": ", 2)).ToDictionary(line => line[0], line => line[1].Split(", "));
    var files = folder == folders[0] ? [.. ours.Keys] : Covering(asked[folder]);
    if (Validator.Run(folder, files, args.FirstOrDefault(), Server) is not { } theirs) return 1;
    results.AddRange(files.Select(file => (file, Findings(file, ours[file], theirs[file]))));
}
return Check.Report(results, settled);

// Each file with a wrong code, and enough others to have every question: all would take the server hours.
List<string> Covering(ILookup<string, string> files)
{
    var left = files.SelectMany(file => file).ToHashSet();
    List<string> covering = [.. files.Where(file => file.Any(question => answers[question] == "invalid")).Select(file => file.Key)];
    foreach (var file in covering) left.ExceptWith(files[file]);
    while (left.Count > 0)
    {
        var next = files.MaxBy(file => file.Count(left.Contains))!;
        covering.Add(next.Key);
        left.ExceptWith(next);
    }
    return covering;
}

// Each error about a code that only one of them reports.
List<(string Key, string Text)> Findings(string file, string[] errors, List<Issue> issues)
{
    var ours = errors.Where(error => Regex.IsMatch(error, "^(INVALID|UNCHECKED)_CODE ")).ToList();
    var theirs = issues.Where(issue => Regex.IsMatch(issue.Id, "^(UNKNOWN_CODESYSTEM|Unknown_Code|UNABLE_TO_INFER|Terminology_)")).ToList();
    return [
        .. ours.Where(error => !theirs.Any(issue => IsAt(error, issue))).Select(error => (Key(file, error), $"{file} {error}: not reported by the validator")),
        .. theirs.Where(issue => !ours.Any(error => IsAt(error, issue))).Select(issue => ($"{file} {issue.Id} {issue.At}", issue.Text)),
    ];
}

// The same for every unknown code of a Coding alone, as in `Questionnaire.item.code`, not in a CodeableConcept.
static string Key(string file, string error) =>
    Regex.IsMatch(error, @"^UNCHECKED_CODE .*(?<!\.coding\[\d+\])$") ? "UNCHECKED_CODE of a Coding alone" : $"{file} {error}";

// The validator reports `code.coding[0].code`, or its `system`, where we report `code.coding[0]`.
// Where we report the concept, it reports its codings too.
static bool IsAt(string error, Issue issue)
{
    var path = error.Split(' ')[1];
    var at = Regex.Replace(issue.At, @"\.(code|system)$", "");
    return Check.IsAt(path, issue.At, "") || Check.IsAt(path, at, "")
        || error.StartsWith("INVALID") && Check.IsAt(path, Regex.Replace(at, @"\.coding\[\d+\]$", ""), "");
}

List<string> Lines(params string[] args) =>
    [.. Suite.Cargo("terminology", args).Split('\n').Select(line => line.TrimEnd('\r')).Where(line => line != "")];

// A few requests at once, of 100 questions each.
async Task Ask(List<string> questions)
{
    using var http = new HttpClient { Timeout = TimeSpan.FromMinutes(2) };
    http.DefaultRequestHeaders.UserAgent.ParseAdd("ironfly-tests");
    http.DefaultRequestHeaders.Accept.Add(new("application/fhir+json"));
    var batches = questions.GroupBy(question => question.StartsWith('\t') ? "CodeSystem" : "ValueSet").SelectMany(g => g.Chunk(100).Select(c => (g.Key, c)));
    await Parallel.ForEachAsync(batches, new ParallelOptions { MaxDegreeOfParallelism = 4 }, async (batch, cancel) =>
    {
        var (type, part) = batch;
        var body = new JsonObject
        {
            ["resourceType"] = "Parameters",
            ["parameter"] = new JsonArray([.. part.Select(Validation)]),
        };
        var content = new StringContent(body.ToJsonString(), Encoding.UTF8, new MediaTypeHeaderValue("application/fhir+json"));
        using var response = await http.PostAsync($"{Server}/{type}/$batch-validate-code", content, cancel);
        response.EnsureSuccessStatusCode();
        using var result = JsonDocument.Parse(await response.Content.ReadAsStringAsync(cancel));
        var found = result.RootElement.GetProperty("parameter").EnumerateArray()
            .Where(p => p.GetProperty("name").GetString() == "validation").Select(p => Answer(p.GetProperty("resource"))).ToList();
        if (found.Count != part.Length) throw new InvalidDataException($"{found.Count} answers to {part.Length} questions");
        lock (answers) foreach (var (question, answer) in part.Zip(found)) answers[question] = answer;
    });
}

// The parameters of `CodeSystem/$validate-code` or `ValueSet/$validate-code`.
static JsonNode Validation(string question)
{
    var fields = question.Split('\t');
    var (valueSet, system, version, code) = (fields[0], fields[1], fields[2], fields[3]);
    var parameters = new JsonArray(Parameter("url", "valueUri", valueSet == "" ? system : valueSet), Parameter("code", "valueCode", code));
    if (valueSet != "") parameters.Add(Parameter("system", "valueUri", system));
    if (version != "") parameters.Add(Parameter(valueSet == "" ? "version" : "systemVersion", "valueString", version));
    var resource = new JsonObject { ["resourceType"] = "Parameters", ["parameter"] = parameters };
    return new JsonObject { ["name"] = "validation", ["resource"] = resource };
}

static JsonNode Parameter(string name, string type, string value) => new JsonObject { ["name"] = name, [type] = value };

// An OperationOutcome says that the server doesn't know the value set, and `x-caused-by-unknown-system` the code system.
static string Answer(JsonElement resource)
{
    if (!resource.TryGetProperty("parameter", out var parameters)) return "unknown";
    var byName = parameters.EnumerateArray().ToLookup(p => p.GetProperty("name").GetString());
    if (byName["result"].Any(p => p.GetProperty("valueBoolean").GetBoolean())) return "valid";
    return byName["x-caused-by-unknown-system"].Any() ? "unknown" : "invalid";
}
