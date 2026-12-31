#!/usr/bin/env dotnet
// Compares the validator with HL7's, and with the tools of `poc/validator/tools.txt`: `dotnet run poc/validator/tests/compare.cs`.
// Runs our cases and the official R4 examples through each: they must find the same rules of R4 broken at the same places,
// and the same references to a wrong type. HL7's test cases record what its validator found, so only ours runs on those.
// Leaves out the examples that define types, which take two thirds of the time, unless you add `-- all`.
// Downloads the examples and test cases into target the first time, and checks their hash.
// Prints UNSETTLED for a difference that isn't settled below.

#:include ../../../tests/check.cs
#:include ../../../tests/suite.cs
#:include ../../../tests/run-validator.cs
#:property PublishAot=false

using System.Diagnostics;
using System.IO.Compression;
using System.Text.Json;
using System.Text.RegularExpressions;

// Each finding, settled against R4: who alone reports which rule, and in what.
var settled = new HashSet<string>
{
    // "The high value includes any matching date/time", so 2012 ends after 2012-03 starts. In FHIRPath, comparing them gives nothing,
    // which it counts as broken: https://hl7.org/fhir/R4/datatypes-definitions.html#Period.end
    """only hl7 per-1 | Patient "name":[{"period":{"start":"2012-03","end":"2012"}},{"period":{"start":"2012-03","end":"2012-03-01"}}]""",
    "only recorded per-1 | encounter-period.json",
    // 5 g is less than 4 kg. It compares only the numbers. That the units differ is another error, which no rule has:
    // https://hl7.org/fhir/R4/datatypes.html#Range
    """only hl7 rng-2 | Observation "valueRange":{"low":{"value":5,"unit":"g"},"high":{"value":4,"unit":"kg"}}""",
    // "The characters between the first '>' and the last '<' delimiters is the content of the <div> element",
    // which isn't XHTML here. It reads only the first div: https://hl7.org/fhir/R4/narrative.html
    """only ironfly txt-1 | Patient "text":{"status":"generated","div":"<div xmlns=\"http://www.w3.org/1999/xhtml\">a</div><div/>"}""",
    // The XPath of txt-1 allows each of its attributes on any element, among them `start`, `value`, `compact` and `bgcolor`:
    // https://hl7.org/fhir/R4/narrative.profile.json
    """only hl7 txt-1 | Patient "text":{"status":"generated","div":"<div xmlns=\"http://www.w3.org/1999/xhtml\"><p border=\"1\">a</p><ol start=\"2\" compact=\"compact\"><li value=\"2\">b</li></ol><table bgcolor=\"#fff\"><tr><td cellhalign=\"left\" cellvalign=\"top\">c</td></tr></table><img src=\"#a\" hspace=\"1\" vspace=\"1\"/></div>"}""",
    // A reference that starts with `#` leads to a contained resource, and no id is `/`. R4 has only `#` for the resource around:
    // https://hl7.org/fhir/R4/references.html#contained
    """only ironfly ref-1 | Patient "managingOrganization":{"reference":"#/"}""",
    "only ironfly ref-1 | signatures/hash-slash-scope.json",
    "only ironfly ref-1 | signatures/ips-counter-signed-ambiguous.json",
    "only ironfly ref-1 | signatures/ips-counter-signed-no-reference.json",
    "only ironfly ref-1 | signatures/ips-counter-signed.json",
    "only ironfly ref-1 | signatures/ips-ed25519-added-provenance.json",
    "only ironfly ref-1 | signatures/ips-ed25519-changed.json",
    "only ironfly ref-1 | signatures/ips-ed25519-crit-unknown.json",
    "only ironfly ref-1 | signatures/ips-ed25519-eddsa.json",
    "only ironfly ref-1 | signatures/ips-ed25519-jws-empty-parts.json",
    "only ironfly ref-1 | signatures/ips-ed25519-jws-two-parts.json",
    "only ironfly ref-1 | signatures/ips-ed25519-kid.json",
    "only ironfly ref-1 | signatures/ips-ed25519-x5c.json",
    // `{"resourceType":"Basic"}` is a resource. What it lacks is a missing element: https://hl7.org/fhir/R4/bundle.html#invs
    """only hl7 bdl-5 | Bundle "type":"collection","entry":[{"resource":{"resourceType":"Basic"}}]""",
    // Its FHIRPath has `no-show`, but the code is `noshow`: https://hl7.org/fhir/R4/valueset-appointmentstatus.html
    """only hl7 app-4 | Appointment "status":"noshow","start":"2012-01-01T00:00:00Z","end":"2012-01-01T00:00:00Z","cancelationReason":{"text":"a"}""",
    // "clinicalStatus SHALL be present if .. category is problem-list-item". Its FHIRPath compares a CodeableConcept with that text,
    // so it can't find one: https://hl7.org/fhir/R4/condition.html#invs
    """only ironfly con-3 | Condition "category":[{"coding":[{"system":"http://terminology.hl7.org/CodeSystem/condition-category","code":"problem-list-item"}]}]""",
    // "IF Scope=privacy, there must be a patient". Its FHIRPath has the system `something`, but the codes are in `consentscope`:
    // https://hl7.org/fhir/R4/valueset-consent-scope.html
    """only ironfly ppc-2 | Consent "policyRule":{"text":"a"},"scope":{"coding":[{"system":"http://terminology.hl7.org/CodeSystem/consentscope","code":"patient-privacy"}]}""",
    """only ironfly ppc-3 | Consent "policyRule":{"text":"a"},"scope":{"coding":[{"system":"http://terminology.hl7.org/CodeSystem/consentscope","code":"research"}]}""",
    """only ironfly ppc-4 | Consent "policyRule":{"text":"a"},"scope":{"coding":[{"system":"http://terminology.hl7.org/CodeSystem/consentscope","code":"adr"}]}""",
    """only ironfly ppc-5 | Consent "policyRule":{"text":"a"},"scope":{"coding":[{"system":"http://terminology.hl7.org/CodeSystem/consentscope","code":"treatment"}]}""",
    // "If kind = instance", and there is no `kind`, which is a missing element: https://hl7.org/fhir/R4/terminologycapabilities.html#invs
    "only hl7 tcp-3 | TerminologyCapabilities \"description\":\"b\"",
    "only hl7 tcp-4 | TerminologyCapabilities \"description\":\"b\"",
    // "A targetProfile can only be specified for parameters of type Reference or Canonical", and this one is a QuestionnaireResponse:
    // https://hl7.org/fhir/R4/operationdefinition.html#invs
    "only ironfly opd-3 | opdef-params.json",
    // A profile, and the definition of an extension, allow fewer types than R4, which we don't check:
    // https://hl7.org/fhir/R4/documentreference.html#resource, https://hl7.org/fhir/R4/extensibility.html#Extension
    "only recorded INVALID_REFERENCE | dr-eh.json",
    "only recorded INVALID_REFERENCE | version-specific-target/ext-target-version-specific-docref-r4.json",
};

var examples = await Suite.Download("https://hl7.org/fhir/R4/examples-json.zip",
    "5b3da7fe910fcd20470d63365317bde3b230118844b8adf77e629fc55ebe2f28", "r4/examples-json.zip");
var testCases = await Suite.Download("https://github.com/FHIR/fhir-test-cases/releases/download/1.9.1/testcases.zip",
    "0386e33bdf304b1ceba6aa2cb7df31b0b0b07a72cdf184110b9a59afc7c8628b", "fhir-test-cases/testcases.zip");
if (examples is null || testCases is null) return 1;
var root = Path.GetDirectoryName(Check.Tests)!;
using (var cargo = Process.Start(new ProcessStartInfo("cargo", ["build", "--quiet", "--release", "--bin", "validate"]) { WorkingDirectory = root })!)
{
    cargo.WaitForExit();
    if (cargo.ExitCode != 0) return 1;
}
// Ironfly first: the others are compared with it. `tests/run-validator.cs` starts HL7's, so it has no command.
List<(string Name, string? Command)> tools = [("ironfly", "target/release/validate -i {input} -o {output}"), ("hl7", null)];
tools.AddRange(File.ReadLines(Path.Combine(root, "poc/validator/tools.txt"))
    .Where(line => line != "" && !line.StartsWith('#'))
    .Select(line => line.Split('|', StringSplitOptions.TrimEntries))
    .Select(fields => (fields[0], (string?)fields[1])));
// Such as `pat-1`. Not those of a profile, such as `us-core-6`.
var rules = File.ReadLines(Path.Combine(root, "poc/validator/rules.txt")).Select(line => line.Split(' ')[0]).ToHashSet();

var work = Path.Combine(root, "target/validator/work");
if (Directory.Exists(work)) Directory.Delete(work, recursive: true);
var input = Directory.CreateDirectory(Path.Combine(work, "input")).FullName;
// Each file, and what it is called here.
var files = new List<(string File, string Name)>();
foreach (var (i, line) in File.ReadLines(Path.Combine(root, "poc/validator/tests/cases.txt")).Index())
{
    if (line == "" || line.StartsWith('#')) continue;
    // `pat-1 contact[1]  | Patient "contact":[..]`
    var resource = line[(line.IndexOf('|') + 1)..].Trim();
    var (type, fields) = (resource[..resource.IndexOf(' ')], resource[resource.IndexOf(' ')..]);
    Add($"case-{i + 1}.json", resource, $$"""{"resourceType":"{{type}}",{{fields}}}""");
}
var cases = files.Count;
var (all, leftOut) = (args.Contains("all"), 0);
using (var zip = ZipFile.OpenRead(examples))
    foreach (var entry in zip.Entries)
    {
        var json = Text(entry);
        // Large ones are Bundles of definitions, or such a long list of codes.
        var isDefinition = json.Length > 1_000_000 || Regex.Match(json, @"""resourceType""\s*:\s*""(\w+)""").Groups[1].Value == "StructureDefinition";
        // Offline, the HL7 validator crashes on its types, such as `date.id`: poc/validator/README.md#tests
        if (isDefinition && !all || entry.Name == "dataelements.json") leftOut++;
        else Add(entry.Name, entry.Name, json);
    }

var outcomes = new Dictionary<string, Dictionary<string, JsonElement>>();
foreach (var tool in tools)
{
    var clock = Stopwatch.StartNew();
    outcomes[tool.Name] = Run(tool, input);
    Console.WriteLine($"{tool.Name} took {clock.Elapsed.TotalSeconds:N0} s for {files.Count} files");
}

var findings = new List<(string File, List<(string Key, string Text)> Found)>();
var (unread, same) = (0, 0);
foreach (var (file, name) in files)
    foreach (var (tool, _) in tools.Skip(1))
        Compare(name, outcomes["ironfly"].GetValueOrDefault(file), tool, outcomes[tool].TryGetValue(file, out var other) ? [other] : []);

// As in tests/hl7.cs: each file, and the outcomes that its tests record.
using var archive = ZipFile.OpenRead(testCases);
using var manifest = JsonDocument.Parse(Open("manifest.json")!);
var recorded = manifest.RootElement.GetProperty("suites").EnumerateArray()
    .SelectMany(suite => suite.GetProperty("suites").EnumerateArray())
    .Where(suite => suite.GetProperty("version").GetString() == "4.0")
    .SelectMany(suite => suite.GetProperty("tests").EnumerateArray())
    .GroupBy(test => test.GetProperty("file").GetString()!, Recorded)
    .Where(test => test.Key.EndsWith(".json") && Open(test.Key) is not null)
    .OrderBy(test => test.Key, StringComparer.Ordinal).ToList();
input = Directory.CreateDirectory(Path.Combine(work, "hl7")).FullName;
foreach (var test in recorded) File.WriteAllText(Path.Combine(input, Flat(test.Key)), Text(archive.GetEntry($"fhir-test-cases/validator/{test.Key}")!));
var ours = Run(tools[0], input);
foreach (var test in recorded) Compare(test.Key, ours.GetValueOrDefault(Flat(test.Key)), "recorded", [.. test.OfType<JsonElement>()]);

var exitCode = Check.Report(findings, settled);
Console.WriteLine($"{cases} cases, {files.Count - cases} examples and {recorded.Count} of HL7's test cases. {same} broken rules found by both");
Console.WriteLine($"{unread} not compared, as Ironfly can't read them. {leftOut} examples that define types left out: {(all ? "dataelements.json, on which the HL7 validator crashes" : "add `-- all`")}");
return exitCode;

void Add(string file, string name, string json)
{
    File.WriteAllText(Path.Combine(input, file), json);
    files.Add((file, name));
}

// The outcome that the tool writes for each file of a folder.
Dictionary<string, JsonElement> Run((string Name, string? Command) tool, string input)
{
    if (tool.Command is null)
    {
        var names = new DirectoryInfo(input).GetFiles().Select(file => file.Name).Order(StringComparer.Ordinal).ToList();
        return Validator.Run(input, names, java: null, server: null, outcome => outcome.Clone()) ?? [];
    }
    var output = $"{input}-{tool.Name}";
    var words = tool.Command.Split(' ', StringSplitOptions.RemoveEmptyEntries)
        .Select(word => word.Replace("{input}", input).Replace("{output}", output)).ToList();
    var program = words[0].Contains('/') ? Path.Combine(root, words[0]) : words[0];
    using var process = Process.Start(new ProcessStartInfo(program, words[1..]) { WorkingDirectory = root, RedirectStandardOutput = true })!;
    var log = process.StandardOutput.ReadToEnd();
    process.WaitForExit();
    if (!Directory.Exists(output))
    {
        Console.WriteLine(log);
        return [];
    }
    return Directory.EnumerateFiles(output).ToDictionary(f => Path.GetFileName(f)!, f => JsonDocument.Parse(File.ReadAllBytes(f)).RootElement);
}

void Compare(string name, JsonElement ours, string tool, List<JsonElement> theirs)
{
    var found = new List<(string Key, string Text)>();
    if (ours.ValueKind == JsonValueKind.Undefined || tool != "recorded" && theirs.Count == 0)
    {
        findings.Add((name, [($"no outcome | {name}", ours.ValueKind == JsonValueKind.Undefined ? "of ironfly" : $"of {tool}")]));
        return;
    }
    // Then it reports nothing else. tests/examples.cs and tests/hl7.cs settle those.
    if (Issues(ours).FirstOrDefault(issue => issue.IsError && Regex.IsMatch(issue.Id, "^[A-Z_]+$")
        && issue.Id is not ("MISSING_ELEMENT" or "INVALID_REFERENCE" or "INVALID_CODE")) is { Id: not null } reason)
    {
        unread++;
        Console.WriteLine($"not read   {name}: {reason.Id} {reason.At}");
        return;
    }
    // `rules of StructureDefinition not checked: sdf-1, sdf-2`
    var notChecked = Issues(ours).Where(issue => issue.Id == "UNCHECKED_RULES")
        .SelectMany(issue => issue.Text.Split(": ")[1].Split(", ")).ToHashSet();
    var a = Issues(ours).Where(issue => rules.Contains(issue.Id) || issue.Id == "INVALID_REFERENCE")
        .Select(issue => (issue.Id, issue.At, issue.Text)).ToList();
    var b = theirs.SelectMany(Broken).Where(broken => !notChecked.Contains(broken.Rule)).Distinct().ToList();
    // Best practice, which HL7 doesn't record.
    if (tool == "recorded") a.RemoveAll(broken => broken.Id == "dom-6");

    // It leaves out the index of a primitive.
    var inA = a.SelectMany(broken => new[] { (broken.Id, broken.At), (broken.Id, Unindexed(broken.At)) }).ToHashSet();
    var inB = b.Select(broken => (broken.Rule, broken.At)).ToHashSet();
    foreach (var (rule, at, text) in a)
        if (inB.Contains((rule, at)) || inB.Contains((rule, Unindexed(at)))) same++;
        else found.Add(($"only ironfly {rule} | {name}", $"{at}: {text}"));
    found.AddRange(b.Where(broken => !inA.Contains((broken.Rule, broken.At)))
        .Select(broken => ($"only {tool} {broken.Rule} | {name}", $"{broken.At}: {broken.Text}")));
    findings.Add((name, found));
}

static string Unindexed(string at) => Regex.Replace(at, @"\[\d+\]$", "");

// What an outcome of the HL7 validator reports of what we check. HL7's test cases record no ids, so its texts tell.
List<(string Rule, string At, string Text)> Broken(JsonElement outcome)
{
    var issues = Issues(outcome);
    // An XHTML that it can't read counts as missing too, so that txt-2 and dom-6 don't hold either.
    var unreadable = issues.Where(issue => issue.Text.StartsWith("Error parsing XHTML")).Select(issue => issue.At).ToHashSet();
    var found = new List<(string Rule, string At, string Text)>();
    foreach (var (_, at, text, isError) in issues)
    {
        // `Constraint failed: pat-1: 'SHALL at least contain ..'`
        var rule = Regex.Match(text, @"^Constraint failed: ([\w-]+): ").Groups[1].Value;
        if (rule == "txt-2" && unreadable.Contains(at) || rule == "dom-6" && unreadable.Contains($"{at}.text.div")) continue;
        if (rules.Contains(rule)) found.Add((rule, at, text));
        // These have no name of a rule. dom-3 is a rule of the resource around: https://hl7.org/fhir/R4/domainresource.html
        else if (text.EndsWith("(dom-3)")) found.Add(("dom-3", at[..at.LastIndexOf(".contained")], text));
        else if (isError && at.EndsWith(".div") && text.Contains(" XHTML")) found.Add(("txt-1", at, text));
        else if (isError && Regex.IsMatch(text, "^(The type '.* is not a valid Target for this element|Invalid Resource target type)"))
            found.Add(("INVALID_REFERENCE", at, text));
    }
    return found;
}

// The HL7 validator writes `Bundle.entry[0].resource/*Patient/null*/.birthDate`, and `value.ofType(Quantity)` for `value[x]`.
static List<(string Id, string At, string Text, bool IsError)> Issues(JsonElement outcome) =>
    !outcome.TryGetProperty("issue", out var issues) ? [] : [.. issues.EnumerateArray().Select(issue => (
        issue.TryGetProperty("extension", out var extensions)
            ? extensions.EnumerateArray().Where(e => e.GetProperty("url").GetString()!.EndsWith("/operationoutcome-message-id"))
                .Select(e => e.EnumerateObject().First(p => p.Name.StartsWith("value")).Value.GetString()!).FirstOrDefault("")
            : "",
        issue.TryGetProperty("expression", out var at) ? Regex.Replace(at[0].GetString()!, @"/\*.*?\*/|\.ofType\(\w+\)|\[x\]", "") : "",
        issue.GetProperty("details").GetProperty("text").GetString()!,
        issue.GetProperty("severity").GetString() is "error" or "fatal"))];

// The outcome is in the manifest, or in a file it names.
JsonElement? Recorded(JsonElement test)
{
    if (!test.TryGetProperty("java", out var java)) return null;
    if (java.ValueKind == JsonValueKind.String)
        return Open($"outcomes/{java.GetString()}") is { } file ? JsonDocument.Parse(file).RootElement : null;
    return java.TryGetProperty("outcome", out var outcome) ? outcome : java;
}

Stream? Open(string name) => archive.GetEntry($"fhir-test-cases/validator/{name}")?.Open();

// `signatures-kid.json` for `signatures/kid.json`, as a folder's own folders aren't read.
static string Flat(string file) => file.Replace('/', '-');

// Without the byte order mark that some start with, which JSON must not have.
static string Text(ZipArchiveEntry entry)
{
    using var reader = new StreamReader(entry.Open());
    return reader.ReadToEnd();
}
