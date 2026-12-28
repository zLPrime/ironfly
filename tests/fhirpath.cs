#!/usr/bin/env dotnet
// Compares `ironfly-fhirpath` with HL7's FHIRPath tests for R4: `dotnet run tests/fhirpath.cs`.
#:package Hl7.Fhir.R4@6.10.0
#:include check.cs
#:include suite.cs
#:property PublishAot=false

using System.IO.Compression;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Xml.Linq;
using Hl7.Fhir.Model;
using Hl7.Fhir.Serialization;

// Each finding, settled against the specification.
var settledTests = new HashSet<string>
{
    // The input has fewer items in `_given` than in `given`, but nulls fill out both arrays: https://hl7.org/fhir/R4/json.html#primitive
    "testPrimitiveExtensions",
    // 10,000 times `not()`, and 20,000 times `+`. HL7's validator refuses so long a path, and the suite accepts the right answer too.
    // FHIRPath has no limit: https://hl7.org/fhirpath/N1/#operator-precedence
    "testHackerDeepNot",
    "testHackerDeepOperators",
    // `999999999999999999 years`. We have no quantities, and an integer has 32 bits: https://hl7.org/fhirpath/N1/#integer
    "testHackerNumberDateAdd",
    "testHackerNumberDateAddSeconds",
};

var zip = await Suite.Download("https://github.com/FHIR/fhir-test-cases/releases/download/1.9.1/testcases.zip",
    "0386e33bdf304b1ceba6aa2cb7df31b0b0b07a72cdf184110b9a59afc7c8628b", "fhir-test-cases/testcases.zip");
if (zip is null) return 1;
using var archive = ZipFile.OpenRead(zip);
var folder = Path.GetFullPath(Path.Combine(Check.Tests, "../target/fhirpath"));
if (Directory.Exists(folder)) Directory.Delete(folder, recursive: true);
Directory.CreateDirectory(folder);

// What FHIR defines for every path: https://hl7.org/fhir/R4/fhirpath.html#vars
var constants = new Dictionary<string, string[]>
{
    ["sct"] = ["String", "http://snomed.info/sct"],
    ["loinc"] = ["String", "http://loinc.org"],
    ["ucum"] = ["String", "http://unitsofmeasure.org"],
    ["vs-administrative-gender"] = ["String", "http://hl7.org/fhir/ValueSet/administrative-gender"],
    ["ext-patient-birthTime"] = ["String", "http://hl7.org/fhir/StructureDefinition/patient-birthTime"],
};

using var suite = archive.GetEntry("fhir-test-cases/r4/fhirpath/tests-fhir-r4.xml")!.Open();
// Without a file, a test only has values of its own.
var tests = XDocument.Load(suite).Descendants("test")
    .Select(test => (Test: test, File: Input(test.Attribute("inputfile")?.Value ?? "patient-example.xml"), Path: PathOf(test)))
    .ToList();
if (Ask(tests.Select(t => (t.File, t.Path))) is not { } answers) return 1;

var passed = 0;
var refused = new List<string>();
var found = tests.Zip(answers, (t, answer) => (t.Test.Attribute("name")!.Value, Findings(t.Test, answer))).ToList();
var failed = Check.Report(found, settledTests);
Console.WriteLine($"{passed} passed, {refused.Count} refused: "
    + string.Join(", ", refused.CountBy(why => why).OrderByDescending(why => why.Value).Select(why => $"{why.Value} {why.Key}")));
return failed;

List<(string Key, string Text)> Findings(XElement test, JsonElement answer)
{
    var expression = test.Element("expression")!;
    var mustFail = expression.Attribute("invalid") is not null;
    var why = answer.ValueKind == JsonValueKind.String ? answer.GetString()! : null;
    var refusal = Regex.Match(why ?? "", @"^\d+: (?!the end )(.*isn't supported|no constant .*|can't (compare|calculate) .*\b[A-Z].*|.* isn't a (date|dateTime|time) of R4)");
    if (refusal.Success)
    {
        // `5 'mg'` and `5 'kg'` both lack units, and `10:30` is as wrong as `10:31`.
        var what = refusal.Groups[1].Value.Replace(" isn't supported", "");
        refused.Add(Regex.Replace(what, "^'.*'|^[0-9]\\S*", text => text.Value[0] == '\'' ? "a unit" : "what"));
        return [];
    }
    var items = why is null ? answer.EnumerateArray().Select(item => item.GetString()!).ToList() : [];
    var expected = test.Elements("output")
        // `@1974-12-25` and `@T12:14`, as the paths have them. Some have no type.
        .Select(o => $"{o.Attribute("type")?.Value} {(Regex.Replace(o.Value, "^@T?", ""))}".Trim()).ToList();
    var agrees = mustFail ? why is not null
        : why is null && items.Count == expected.Count
            && items.Zip(expected).All(i => i.First == i.Second || i.First.EndsWith(" " + i.Second));
    if (agrees)
    {
        passed++;
        return [];
    }
    var path = Regex.Replace(expression.Value, @"\s+", " ");
    return [(test.Attribute("name")!.Value, $"{(path.Length > 200 ? path[..200] + "..." : path)}\n  HL7:     "
        + $"{(mustFail ? "an error" : string.Join(" | ", expected))}\n  Ironfly: {why ?? string.Join(" | ", items)}")];
}

/// What Ironfly finds: an array for each path, or the text of its error. Null if it didn't run.
List<JsonElement>? Ask(IEnumerable<(string File, string Path)> questions)
{
    var asked = questions.Select((q, i) => (q.File, q.Path, Index: i)).GroupBy(q => q.File).ToList();
    using (var file = File.Create(Path.Combine(folder, "questions.json")))
        JsonSerializer.Serialize(file, new { constants, files = asked.Select(q => new { file = q.Key, paths = q.Select(p => p.Path) }) });
    var log = Suite.Cargo("answers", "--ignored");
    if (!log.Contains("test result: ok"))
    {
        Console.WriteLine(log);
        return null;
    }
    using var answers = JsonDocument.Parse(File.ReadAllBytes(Path.Combine(folder, "answers.json")));
    var found = asked.Zip(answers.RootElement.EnumerateArray(), (q, all) => q.Zip(all.EnumerateArray(), (one, answer) => (one.Index, Answer: answer.Clone())));
    return [.. found.SelectMany(f => f).OrderBy(f => f.Index).Select(f => f.Answer)];
}

/// The test's path, where a constant gives each date, as Ironfly doesn't read `@2012-04-15`.
string PathOf(XElement test)
{
    var path = Regex.Replace(test.Element("expression")!.Value,
        @"@(\d{4}(-\d\d(-\d\d)?)?(?<T>T)?|T(?=\d))(?<time>\d\d(:\d\d(:\d\d(\.\d+)?)?)?(Z|[+-]\d\d:\d\d)?)?", date =>
    {
        var kind = date.Value.StartsWith("@T") ? "Time" : date.Value.Contains('T') ? "DateTime" : "Date";
        constants[date.Value] = [kind, date.Value.TrimStart('@', 'T').TrimEnd('T')];
        return $"%`{date.Value}`";
    });
    // The boolean that the items count as.
    return test.Attribute("predicate")?.Value == "true" ? $"({path}) and true" : path;
}

/// The JSON of a file, where Firely turns XML into it.
string Input(string name)
{
    var path = Path.Combine(folder, Path.ChangeExtension(name, ".json"));
    if (File.Exists(path)) return path;
    using var reader = new StreamReader(archive.GetEntry($"fhir-test-cases/r4/{name}")!.Open());
    var text = reader.ReadToEnd();
    if (name.EndsWith(".xml"))
    {
        // Firely writes `9.5e2` as `950` and can't hold `1e999999999`, so it gets another number instead.
        var numbers = new List<string>();
        text = Regex.Replace(text, "(?<=value=\")-?[0-9.]+[eE][-+]?[0-9]+(?=\")", number =>
        {
            numbers.Add(number.Value);
            return $"98765{numbers.Count:000}";
        });
        // An extension comes after the status in one file. The order isn't part of the JSON.
        FhirXmlDeserializer.RECOVERABLE.TryDeserializeResource(text, out var resource, out _);
        text = Regex.Replace(resource!.ToJson(), "98765(...)", number => numbers[int.Parse(number.Groups[1].Value) - 1]);
    }
    File.WriteAllText(path, text);
    return path;
}
