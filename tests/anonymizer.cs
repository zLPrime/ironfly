#!/usr/bin/env dotnet
// Compares the anonymizer with the tools of `anonymizer/tools.txt`: `dotnet run tests/anonymizer.cs`.
// Runs Microsoft's own tests through each, then the official R4 examples, and compares the results.
// Downloads Microsoft's tool, its tests and the examples into target the first time, and checks their hash.
// Prints UNSETTLED for a test that a tool fails, or a file the tools treat differently, unless it is settled below.

#:include check.cs
#:include suite.cs
#:property PublishAot=false

using System.Diagnostics;
using System.IO.Compression;
using System.Text.Json;
using System.Text.RegularExpressions;

// Each finding, settled against R4.
var settled = new HashSet<string>
{
    // Not valid R4: `communication` repeats, so it is an array. https://hl7.org/fhir/R4/patient.html
    "generalize-patient-config patient-generalize ironfly",
    // A time without a zone: https://hl7.org/fhir/R4/datatypes.html#dateTime
    "common-config patient-special-content ironfly",
    // "UUIDs in URIs SHALL also be represented in lowercase": https://hl7.org/fhir/R4/datatypes.html#id
    "capabilitystatement-example.json microsoft",
    "terminologycapabilities-example.json microsoft",
};

// Microsoft's tool stops at the first file it can't read, so these aren't among the many.
string[] stops =
[
    "package-min-ver.json", // Not a resource.
    "observation-decimal.json", // It has exponents, which R4 allows: https://hl7.org/fhir/R4/datatypes.html#decimal
];

// Of the release v4.2.2.
const string Commit = "ebb8f3017c99e9895c2fea66037c45c4b879ba27";
const string Repository = "https://github.com/microsoft/Tools-for-Health-Data-Anonymization";
var release = await Suite.Download($"{Repository}/releases/download/v4.2.2/Microsoft.Health.Fhir.Anonymizer.R4.CommandLineTool.zip",
    "ee30fb393246f2257f5244d0c510d5b0cfc7004c14505bf4df59cefbb21ea76a", "anonymizer/microsoft.zip");
var source = await Suite.Download($"{Repository}/archive/{Commit}.zip",
    "f2d455b4e60fbf155f76ddc308553a29834078201f1139616c4556e9c2f8fa56", "anonymizer/tests.zip");
var examples = await Suite.Download("https://hl7.org/fhir/R4/examples-json.zip",
    "5b3da7fe910fcd20470d63365317bde3b230118844b8adf77e629fc55ebe2f28", "r4/examples-json.zip");
if (release is null || source is null || examples is null) return 1;
var root = Path.GetDirectoryName(Check.Tests)!;
var target = Path.GetDirectoryName(release)!;
ZipFile.ExtractToDirectory(release, Path.Combine(target, "microsoft"), overwriteFiles: true);

// Microsoft's C# tests as a table: the rules, the input, and the expected result. Without one, it must be an error.
(string Rules, string Input, string? Expected)[] tests =
[
    // ResourceTests.cs
    ("common-config", "patient-basic", "patient-basic-target"),
    ("redact-all-config", "patient-basic", "patient-redact-all-target"),
    ("common-config", "patient-special-content", "patient-special-content-target"),
    ("common-config", "patient-null-date", "patient-null-date-target"),
    ("common-no-partial-config", "patient-no-partial", "patient-no-partial-target"),
    ("substitute-primitive", "patient-substitute-primitive", "patient-substitute-primitive-target"),
    ("substitute-complex", "patient-substitute-complex", "patient-substitute-complex-target"),
    ("substitute-conflict-rules", "patient-substitute-conflict-rules", "patient-substitute-conflict-rules-target"),
    ("generalize-patient-config", "patient-generalize", "patient-generalize-target"),
    ("substitute-multiple", "patient-substitute-multiple", "patient-substitute-multiple-target"),
    ("substitute-multiple-2", "patient-substitute-multiple-2", "patient-substitute-multiple-2-target"),
    ("configuration-skip-processing-error", "patient-basic", "patient-empty"),
    ("configuration-raise-processing-error", "patient-basic", null),
    ("configuration-without-processing-error", "patient-basic", null),
    // CollectionResourceTests.cs
    ("common-config", "contained-basic", "contained-basic-target"),
    ("configuration-skip-processing-error", "contained-basic", "condition-empty"),
    ("configuration-raise-processing-error", "contained-basic", null),
    ("common-config", "bundle-basic", "bundle-basic-target"),
    ("configuration-skip-processing-error", "bundle-basic", "bundle-empty"),
    ("configuration-raise-processing-error", "bundle-basic", null),
    ("common-config", "contained-in-bundle", "contained-in-bundle-target"),
    ("redact-all-config", "contained-basic", "contained-redact-all-target"),
    ("redact-all-config", "bundle-basic", "bundle-redact-all-target"),
    ("redact-all-config", "contained-in-bundle", "contained-in-bundle-redact-all-target"),
    ("substitute-multiple", "contained-substitute", "contained-substitute-target"),
    ("substitute-multiple", "bundle-substitute", "bundle-substitute-target"),
    // VersionSpecificTests.cs of R4
    ("r4-configuration-sample", "R4OnlyResource/OrganizationAffiliation", "R4OnlyResource/OrganizationAffiliation-target"),
    ("r4-configuration-sample", "R4OnlyResource/MedicinalProduct", "R4OnlyResource/MedicinalProduct-target"),
    ("r4-configuration-sample", "R4OnlyResource/ServiceRequest", "R4OnlyResource/ServiceRequest-target"),
    ("r4-configuration-sample", "R4OnlyResource/Claim-R4", "R4OnlyResource/Claim-R4-target"),
    ("r4-configuration-sample", "R4OnlyResource/Account-R4", "R4OnlyResource/Account-R4-target"),
    ("r4-configuration-sample", "R4OnlyResource/Contract-R4", "R4OnlyResource/Contract-R4-target"),
    // STU3 isn't R4.
    ("r4-configuration-sample", "Stu3OnlyResource/DeviceComponent", null),
    ("r4-configuration-sample", "Stu3OnlyResource/ProcessRequest", null),
    ("r4-configuration-sample", "Stu3OnlyResource/ProcessResponse", null),
    ("r4-configuration-sample", "Stu3OnlyResource/Claim-Stu3", null),
    ("r4-configuration-sample", "Stu3OnlyResource/Account-Stu3", null),
    ("r4-configuration-sample", "Stu3OnlyResource/Contract-Stu3", null),
];

using (var cargo = Process.Start(new ProcessStartInfo("cargo", ["build", "--quiet", "--release", "--bin", "anonymize"]) { WorkingDirectory = root })!)
{
    cargo.WaitForExit();
    if (cargo.ExitCode != 0) return 1;
}
// Ironfly first: the others are compared with it.
List<(string Name, string Command)> tools = [("ironfly", "target/release/anonymize -i {input} -o {output} -c {rules}")];
tools.AddRange(File.ReadLines(Path.Combine(root, "anonymizer/tools.txt"))
    .Where(line => line != "" && !line.StartsWith('#'))
    .Select(line => line.Split('|', StringSplitOptions.TrimEntries))
    .Select(fields => (fields[0], fields[1])));

var work = Path.Combine(target, "work");
if (Directory.Exists(work)) Directory.Delete(work, recursive: true);
var rules = Path.Combine(work, "rules");
Directory.CreateDirectory(rules);
using var archive = ZipFile.OpenRead(source);
var texts = archive.Entries.Where(e => e.Name.EndsWith(".json") && e.FullName.Contains("FunctionalTests/"))
    .ToDictionary(e => e.FullName[(e.FullName.IndexOf("FunctionalTests/") + "FunctionalTests/".Length)..], Text);
foreach (var name in tests.Select(test => test.Rules).Distinct())
    File.WriteAllText(Path.Combine(rules, name + ".json"), texts.GetValueOrDefault($"Configurations/{name}.json") ?? texts[$"{name}.json"]);

// Each test in a run of its own, as an error can stop the others.
var findings = new List<(string File, List<(string Key, string Text)> Found)>();
var passed = tools.ToDictionary(tool => tool.Name, _ => 0);
Parallel.ForEach(tests.Index(), new() { MaxDegreeOfParallelism = 4 }, numbered =>
{
    var (i, test) = numbered;
    var name = $"{test.Rules} {test.Input}";
    var input = Path.Combine(work, $"test-{i}");
    var file = Path.GetFileName(test.Input) + ".json";
    Directory.CreateDirectory(input);
    File.WriteAllText(Path.Combine(input, file), texts[$"TestResources/{test.Input}.json"]);
    var found = new List<(string Key, string Text)>();
    foreach (var tool in tools)
    {
        var run = Run(tool, input, test.Rules);
        var result = run.Results.GetValueOrDefault(file);
        var expected = test.Expected is null ? null : texts[$"TestResources/{test.Expected}.json"];
        var why = (result, expected) switch
        {
            (null, null) => null,
            (null, _) => $"error: {run.Log}",
            (_, null) => "no error",
            _ => Difference(expected, result),
        };
        lock (findings)
            if (why is null) passed[tool.Name]++;
            else found.Add(($"{name} {tool.Name}", why));
    }
    lock (findings) findings.Add((name, found));
});
findings.Sort((a, b) => string.CompareOrdinal(a.File, b.File));

// One file, then many in one run, to compare more than the start of a program.
var one = tools.ToDictionary(tool => tool.Name, tool => Run(tool, Path.Combine(work, "test-0"), "common-config").Time);
// Not the definitions, such as a ValueSet, or a Bundle of them: they are no data of patients, and take most of the time.
string[] definitions = ["StructureDefinition", "ValueSet", "CodeSystem", "ConceptMap", "Questionnaire", "OperationDefinition", "SearchParameter"];
// In four parts: the first runs alone, to be timed, and then the others at once.
var parts = Enumerable.Range(0, 4).Select(i => Path.Combine(work, $"examples-{i}")).ToArray();
foreach (var part in parts) Directory.CreateDirectory(part);
var files = new List<string>();
using (var zip = ZipFile.OpenRead(examples))
    foreach (var entry in zip.Entries)
    {
        var json = Text(entry);
        var types = Regex.Matches(json, @"""resourceType""\s*:\s*""(\w+)""").Select(m => m.Groups[1].Value);
        if (!types.Any(definitions.Contains) && !stops.Contains(entry.Name))
        {
            File.WriteAllText(Path.Combine(parts[files.Count % parts.Length], entry.Name), json);
            files.Add(entry.Name);
        }
    }
var first = tools.ToDictionary(tool => tool.Name, tool => Run(tool, parts[0], "r4-configuration-sample"));
var many = tools.ToDictionary(tool => tool.Name, tool => parts.Skip(1).AsParallel()
    .Select(part => Run(tool, part, "r4-configuration-sample").Results).ToList()
    .Append(first[tool.Name].Results).SelectMany(results => results).ToDictionary());
foreach (var file in files.Order(StringComparer.Ordinal))
{
    var found = new List<(string Key, string Text)>();
    foreach (var (name, _) in tools.Skip(1))
    {
        var why = (many["ironfly"].GetValueOrDefault(file), many[name].GetValueOrDefault(file)) switch
        {
            (null, null) => null,
            (null, _) => "error only in ironfly",
            (_, null) => $"error only in {name}",
            var (a, b) => Difference(a, b, isTool: true),
        };
        if (why is not null) found.Add(($"{file} {name}", why));
    }
    findings.Add((file, found));
}

var exitCode = Check.Report(findings, settled);
Console.WriteLine($"\n{"",-24}{string.Concat(tools.Select(t => $"{t.Name,12}"))}");
Row($"{tests.Length} tests passed", t => $"{passed[t]}");
Row("One file", t => $"{one[t].TotalMilliseconds:N0} ms");
Row($"{Directory.GetFiles(parts[0]).Length} files in one run", t => $"{first[t].Time.TotalSeconds:N1} s");
Row($"Errors in {files.Count} files", t => $"{files.Count - many[t].Count}");
return exitCode;

void Row(string name, Func<string, string> value) =>
    Console.WriteLine($"{name,-24}{string.Concat(tools.Select(t => $"{value(t.Name),12}"))}");

// What the tool wrote for each file of a folder, what it printed, and how long it took.
(Dictionary<string, string> Results, string Log, TimeSpan Time) Run((string Name, string Command) tool, string input, string rulesName)
{
    var output = Path.Combine(work, $"{Path.GetFileName(input)}-{tool.Name}");
    if (Directory.Exists(output)) Directory.Delete(output, recursive: true);
    var words = tool.Command.Split(' ', StringSplitOptions.RemoveEmptyEntries)
        .Select(word => word.Replace("{input}", input).Replace("{output}", output)
            .Replace("{rules}", Path.Combine(rules, rulesName + ".json"))).ToList();
    var program = words[0].Contains('/') ? Path.Combine(root, words[0]) : words[0];
    var clock = Stopwatch.StartNew();
    using var process = Process.Start(new ProcessStartInfo(program, words[1..])
    {
        WorkingDirectory = root,
        RedirectStandardOutput = true,
        RedirectStandardError = true,
    })!;
    var standard = process.StandardOutput.ReadToEndAsync();
    var error = process.StandardError.ReadToEndAsync();
    process.WaitForExit();
    var time = clock.Elapsed;
    var results = Directory.Exists(output)
        ? Directory.EnumerateFiles(output).ToDictionary(f => Path.GetFileName(f)!, File.ReadAllText)
        : [];
    File.WriteAllText(output + ".log", standard.Result + error.Result);
    // Microsoft's message, or the first line.
    var lines = error.Result.Split('\n', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries);
    var log = lines.FirstOrDefault(line => line.StartsWith("ErrorMessage")) ?? lines.FirstOrDefault() ?? $"exit code {process.ExitCode}";
    return (results, log, time);
}

// Without the byte order mark that some start with, which JSON must not have.
static string Text(ZipArchiveEntry entry)
{
    using var reader = new StreamReader(entry.Open());
    return reader.ReadToEnd();
}

// The first place where they differ, or null. Ignores property order and whitespace, but not number text.
// Nor what R4 settles for every file, if `got` is another tool's:
// - Text without the spaces around it. R4 allows them: https://hl7.org/fhir/R4/datatypes.html#string
// - The same instant, written `+00:00` for `Z`, or without `.000`. Both are valid: https://hl7.org/fhir/R4/datatypes.html#instant
// - An extension that lost its `url`, which R4 requires, so we remove it: https://hl7.org/fhir/R4/extensibility.html#Extension
static string? Difference(string expected, string got, bool isTool = false)
{
    var options = new JsonDocumentOptions { MaxDepth = 100 };
    using var a = JsonDocument.Parse(expected, options);
    using var b = JsonDocument.Parse(got, options);
    return Compare(a.RootElement, b.RootElement, "");

    string? Compare(JsonElement a, JsonElement b, string path)
    {
        if (a.ValueKind == JsonValueKind.Object && b.ValueKind == JsonValueKind.Object)
            return a.EnumerateObject().Concat(b.EnumerateObject()).Select(p => p.Name).Distinct()
                .Select(name => (a.TryGetProperty(name, out var x), b.TryGetProperty(name, out var y)) switch
                {
                    (true, false) => $"{path}.{name}: {Short(x)} is missing",
                    (false, true) => isTool && IsBroken(name, y) ? null : $"{path}.{name}: {Short(y)} is extra",
                    _ => Compare(x, y, $"{path}.{name}"),
                })
                .FirstOrDefault(why => why is not null);
        if (a.ValueKind == JsonValueKind.Array && b.ValueKind == JsonValueKind.Array)
        {
            var isExtension = path.EndsWith("xtension");
            var items = b.EnumerateArray().Where(item => !(isTool && isExtension && LostUrl(item))).ToList();
            if (a.GetArrayLength() == items.Count)
                return a.EnumerateArray().Zip(items).Index()
                    .Select(item => Compare(item.Item.First, item.Item.Second, $"{path}[{item.Index}]"))
                    .FirstOrDefault(why => why is not null);
        }
        var same = a.ValueKind == JsonValueKind.String && b.ValueKind == JsonValueKind.String
            ? a.GetString() == b.GetString() || isTool && (a.GetString()!.Trim() == b.GetString() || IsSameInstant(a.GetString()!, b.GetString()!))
            : a.GetRawText() == b.GetRawText();
        return same ? null : $"{path}: {Short(b)} instead of {Short(a)}";
    }

    static bool IsBroken(string name, JsonElement json) => json.ValueKind switch
    {
        JsonValueKind.Array => name.EndsWith("xtension") && json.EnumerateArray().All(LostUrl),
        JsonValueKind.Object => json.EnumerateObject().All(p => IsBroken(p.Name, p.Value)),
        _ => false,
    };

    static bool LostUrl(JsonElement extension) => !extension.TryGetProperty("url", out _);

    static bool IsSameInstant(string a, string b)
    {
        const string Zoned = @"^\d{4}-\d\d-\d\dT[\d:.]+(Z|[+-]\d\d:\d\d)$";
        return Regex.IsMatch(a, Zoned) && Regex.IsMatch(b, Zoned)
            && DateTimeOffset.Parse(a) is var x && DateTimeOffset.Parse(b) is var y && x == y && x.Offset == y.Offset;
    }

    static string Short(JsonElement json) => json.GetRawText() is { Length: > 60 } text ? text[..60] + "…" : json.GetRawText();
}
