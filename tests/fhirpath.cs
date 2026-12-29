#!/usr/bin/env dotnet
// Runs HL7's FHIRPath tests for R4 through `ironfly-fhirpath`, and compares it with Firely on every official R4 JSON example:
// `dotnet run tests/fhirpath.cs`. Downloads both into target the first time, and checks their hash. Takes about a minute.
// Each path gives the right result, or is refused with an error because Ironfly doesn't support it. Prints how often, and of what.
// Prints UNSETTLED for anything else, unless it is settled below.
#:package Hl7.Fhir.R4@6.10.0
#:include check.cs
#:include suite.cs
#:include firely-round-trip.cs
#:property PublishAot=false
#:property ServerGarbageCollection=true

using System.IO.Compression;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Xml.Linq;
using Hl7.Fhir.FhirPath;
using Hl7.Fhir.Model;
using Hl7.Fhir.Serialization;
using Hl7.FhirPath;

// Each finding with what Ironfly gives, settled against the specification. First, HL7's tests.
var settledTests = new HashSet<string>
{
    // The input has fewer items in `_given` than in `given`, but nulls fill out both arrays: https://hl7.org/fhir/R4/json.html#primitive
    "testPrimitiveExtensions => [Error { category: MetadataMismatch, path: \"Patient.name[0].given\", message: \"2 values, 1 metadata\" }]",
    // 10,000 times `not()`, and 20,000 times `+`. HL7's validator refuses so long a path. The suite lets each engine have its own limit:
    // https://github.com/FHIR/fhir-test-cases/blob/1.9.1/r4/fhirpath/tests-fhir-r4.xml
    "testHackerDeepNot => boolean true",
    "testHackerDeepOperators => integer 20001",
    // `999999999999999999 years` is a quantity, which we don't support: https://hl7.org/fhirpath/N1/#time-valued-quantities
    "testHackerNumberDateAdd => 17: 999999999999999999 is too large for an integer, but 999999999999999999.0 works",
    "testHackerNumberDateAddSeconds => 27: 999999999999999999 is too large for an integer, but 999999999999999999.0 works",
    // A boundary is the least or the greatest possible value, so 0.0034 must be between its two:
    // https://github.com/HL7/FHIRPath/blob/master/input/pages/index.md#highboundaryprecision-integer-decimal--quantity--date--datetime--time
    "LowBoundaryDecimal15 => decimal -0.1",
    "HighBoundaryDecimal15 => decimal 0.1",
    "HighBoundaryDecimal16 => decimal -0.1",
    // There, a precision that is too large gives nothing for every type. HL7 has an error for a date, but nothing for a decimal.
    "testHackerNumberDateBoundary => nothing",
};

// The official examples, compared with Firely.
var settledExamples = new HashSet<string>
{
    // A primitive with only an extension is still an element of its type: https://hl7.org/fhir/R4/fhirpath.html#functions
    // Firely finds it with `event`, but not with these, and takes it for `true`.
    "activitydefinition-administer-zika-virus-exposure-assessment.json ActivityDefinition.timing.event.extension('http://hl7.org/fhir/StructureDefinition/cqf-expression').value => Expression",
    "activitydefinition-administer-zika-virus-exposure-assessment.json ActivityDefinition.timing.event.ofType(dateTime) => dateTime",
    "activitydefinition-example.json ActivityDefinition.timing.event.extension('http://hl7.org/fhir/StructureDefinition/cqf-expression').value => Expression",
    "activitydefinition-example.json ActivityDefinition.timing.event.ofType(dateTime) => dateTime",
    "activitydefinition-order-serum-dengue-virus-igm.json ActivityDefinition.timing.event.extension('http://hl7.org/fhir/StructureDefinition/cqf-expression').value => Expression",
    "activitydefinition-order-serum-dengue-virus-igm.json ActivityDefinition.timing.event.ofType(dateTime) => dateTime",
    "activitydefinition-order-serum-zika-dengue-virus-igm.json ActivityDefinition.timing.event.extension('http://hl7.org/fhir/StructureDefinition/cqf-expression').value => Expression",
    "activitydefinition-order-serum-zika-dengue-virus-igm.json ActivityDefinition.timing.event.ofType(dateTime) => dateTime",
    "activitydefinition-predecessor-example.json ActivityDefinition.timing.event.extension('http://hl7.org/fhir/StructureDefinition/cqf-expression').value => Expression",
    "activitydefinition-predecessor-example.json ActivityDefinition.timing.event.ofType(dateTime) => dateTime",
    "activitydefinition-provide-mosquito-prevention-advice.json ActivityDefinition.timing.event.extension('http://hl7.org/fhir/StructureDefinition/cqf-expression').value => Expression",
    "activitydefinition-provide-mosquito-prevention-advice.json ActivityDefinition.timing.event.ofType(dateTime) => dateTime",
    "json-edge-cases.json Patient.active.extension('http://example.org/fhir/StructureDefinition/recordStatus').value => code archived",
    "json-edge-cases.json Patient.active.ofType(boolean) => boolean",
    "json-edge-cases.json Patient.active.where($this) => nothing",
    "plandefinition-example-cardiology-os.json PlanDefinition.contained.timing.event.extension('http://hl7.org/fhir/StructureDefinition/cqf-expression').value => Expression",
    "plandefinition-example-cardiology-os.json PlanDefinition.contained.timing.event.ofType(dateTime) => dateTime",
    "plandefinition-example.json PlanDefinition.contained.timing.event.extension('http://hl7.org/fhir/StructureDefinition/cqf-expression').value => Expression",
    "plandefinition-example.json PlanDefinition.contained.timing.event.ofType(dateTime) => dateTime",
    // A result that is too large for an integer is empty: https://hl7.org/fhirpath/N1/#math-2. Firely gives a wrong number.
    "dataelements.json Bundle.entry.resource.snapshot.element.maxValue[0] + 1 => nothing",
    "dataelements.json Bundle.entry.resource.snapshot.element.maxValue[0] * 3 => nothing",
    "dataelements.json Bundle.entry.resource.snapshot.element.minValue[0] * 3 => nothing",
    "dataelements.json -Bundle.entry.resource.snapshot.element.minValue[0] => nothing",
    "integer.profile.json StructureDefinition.differential.element.maxValue[0] + 1 => nothing",
    "integer.profile.json StructureDefinition.differential.element.maxValue[0] * 3 => nothing",
    "integer.profile.json StructureDefinition.differential.element.minValue[0] * 3 => nothing",
    "integer.profile.json -StructureDefinition.differential.element.minValue[0] => nothing",
    "integer.profile.json StructureDefinition.snapshot.element.maxValue[0] + 1 => nothing",
    "integer.profile.json StructureDefinition.snapshot.element.maxValue[0] * 3 => nothing",
    "integer.profile.json StructureDefinition.snapshot.element.minValue[0] * 3 => nothing",
    "integer.profile.json -StructureDefinition.snapshot.element.minValue[0] => nothing",
    "profiles-types.json Bundle.entry.resource.differential.element.maxValue[0] + 1 => nothing",
    "profiles-types.json Bundle.entry.resource.differential.element.maxValue[0] * 3 => nothing",
    "profiles-types.json Bundle.entry.resource.differential.element.minValue[0] * 3 => nothing",
    "profiles-types.json -Bundle.entry.resource.differential.element.minValue[0] => nothing",
    "profiles-types.json Bundle.entry.resource.snapshot.element.maxValue[0] + 1 => nothing",
    "profiles-types.json Bundle.entry.resource.snapshot.element.maxValue[0] * 3 => nothing",
    "profiles-types.json Bundle.entry.resource.snapshot.element.minValue[0] * 3 => nothing",
    "profiles-types.json -Bundle.entry.resource.snapshot.element.minValue[0] => nothing",
    "sequence-graphic-example-3.json MolecularSequence.variant.start[0] * 3 => nothing",
    // A date, and a time with a zone. Which zone the date is read in "is an implementation decision":
    // https://hl7.org/fhirpath/N1/#datetime-equality. Firely takes UTC, we take that of the time.
    "diagnosticreport-example-dxa.json DiagnosticReport.issued[0] >= DiagnosticReport.effective[0] => boolean true",
    "diagnosticreport-example-dxa.json DiagnosticReport.issued[0] = DiagnosticReport.effective[0] => boolean false",
    "provenance-example-cwl.json Provenance.recorded[0] >= Provenance.occurred.start[0] => boolean true",
    "provenance-example-cwl.json Provenance.recorded[0] = Provenance.occurred.start[0] => boolean false",
    "provenance-example.json Provenance.recorded[0] >= Provenance.occurred.start[0] => nothing",
    "provenance-example.json Provenance.recorded[0] = Provenance.occurred.start[0] => nothing",
    "task-example-fm-poll.json Task.input.value.end[0] >= Task.authoredOn[0] => nothing",
    "task-example-fm-poll.json Task.input.value.end[0] = Task.authoredOn[0] => nothing",
    "v3-codesystems.json Bundle.entry.resource.meta.lastUpdated[0] >= Bundle.entry.resource.date[0] => nothing",
    "v3-codesystems.json Bundle.entry.resource.meta.lastUpdated[0] = Bundle.entry.resource.date[0] => nothing",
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
var failed = Check.Report(found, settledTests, "tests");
Console.WriteLine($"{passed} passed, {refused.Count} refused");
// Otherwise a part that breaks would only count as refused.
const int supported = 315;
if (passed != supported)
{
    Console.WriteLine($"UNSETTLED  {supported} should pass");
    failed = 1;
}
Console.WriteLine("What was refused: " + string.Join(", ", refused.CountBy(what => what).OrderByDescending(what => what.Value).Select(what => $"{what.Value} {what.Key}")) + "\n");

if (await Suite.Download("https://hl7.org/fhir/R4/examples-json.zip",
    "5b3da7fe910fcd20470d63365317bde3b230118844b8adf77e629fc55ebe2f28", "r4/examples-json.zip") is not { } examples) return 1;
var examplesFolder = Path.Combine(folder, "examples");
ZipFile.ExtractToDirectory(examples, examplesFolder);
// Those that Firely reads. `tests/examples.cs` settles the rest.
var asked = Directory.GetFiles(examplesFolder, "*.json").Order(StringComparer.Ordinal).AsParallel().AsOrdered()
    .SelectMany(file => Firely.RoundTrip(File.ReadAllBytes(file), out var resource) == "ok"
        ? Paths(resource!).Select(path => (File: file, Resource: resource!, Path: path)) : [])
    .ToList();
// Meanwhile, as each takes a while.
var ironfly = System.Threading.Tasks.Task.Run(() => Ask(asked.Select(q => (q.File, q.Path))));
// Compiling a path takes longer than evaluating it, so each is compiled once. `resource.Select(path)` took 6 minutes.
var compiler = new FhirPathCompiler();
var firely = asked.Select((q, i) => (q.Resource, q.Path, Index: i)).GroupBy(q => q.Path).AsParallel()
    .SelectMany(same =>
    {
        var path = compiler.Compile(same.Key);
        return same.Select(q => (q.Index, Found: Evaluate(path, q.Resource, q.Path)));
    })
    .OrderBy(answer => answer.Index).Select(answer => answer.Found).ToList();
if (await ironfly is not { } ours) return 1;
var differences = asked.Zip(firely, ours).GroupBy(both => Path.GetFileName(both.First.File), both => Difference(both.First.File, both.First.Path, both.Second, both.Third))
    .Select(file => (file.Key, file.OfType<(string, string)>().ToList())).ToList();
failed |= Check.Report(differences, settledExamples);
Console.WriteLine($"{asked.Count} paths, {firely.Count(found => found.StartsWith("error"))} of them an error in Firely");
return failed;

(string Key, string Text)? Difference(string file, string path, string firely, JsonElement answer)
{
    var ironfly = answer.ValueKind == JsonValueKind.String ? "error: " + answer.GetString()
        : string.Join(" | ", answer.EnumerateArray().Select(item => item.GetString()));
    if (firely == ironfly || firely.StartsWith("error") && ironfly.StartsWith("error")) return null;
    return ($"{Path.GetFileName(file)} {path} => {Short(ironfly)}", $"\n  Firely: {Short(firely)}");
}

string Short(string text) => text == "" ? "nothing" : text.Length > 200 ? text[..200] + "..." : text;

List<(string Key, string Text)> Findings(XElement test, JsonElement answer)
{
    var expression = test.Element("expression")!;
    var mustFail = expression.Attribute("invalid") is not null;
    var why = answer.ValueKind == JsonValueKind.String ? answer.GetString()! : null;
    var refusal = Regex.Match(why ?? "", @"^\d+: (?!the end )(.*isn't supported|no constant .*|can't (compare|calculate) .*\b[A-Z].*|no boundary for Quantity|.* isn't a (date|dateTime|time) of R4)");
    if (refusal.Success)
    {
        // `5 'mg'` and `5 'kg'` both lack units, and `10:30` is as wrong as `10:31`.
        var what = refusal.Groups[1].Value.Replace(" isn't supported", "");
        refused.Add(Regex.Replace(what, "^'.*'|^[0-9]\\S*", text => text.Value[0] == '\'' ? "a unit" : "a value"));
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
    return [($"{test.Attribute("name")!.Value} => {Short(why ?? string.Join(" | ", items))}",
        $"{Short(path)}\n  HL7: {(mustFail ? "an error" : Short(string.Join(" | ", expected)))}")];
}

/// A path for each element of the resource, and more with each operator and function that fits what is there.
IEnumerable<string> Paths(Resource resource)
{
    var byPath = new SortedDictionary<string, List<Base>>(StringComparer.Ordinal);
    Add(resource.TypeName, resource);

    string? date = null;
    foreach (var (path, all) in byPath)
    {
        yield return path;
        yield return $"{path}.exists()";
        yield return $"{path}[1]";
        foreach (var url in all.OfType<IExtendable>().SelectMany(e => e.Extension).Select(e => e.Url).Distinct())
            yield return $"{path}.extension('{url}').value";
        // A choice can have several types, which don't compare.
        if (all.Select(TypeOf).Distinct().Count() > 1) continue;
        // One can't ask for an abstract type.
        if (TypeOf(all[0]) is not ("Element" or "BackboneElement")) yield return $"{path}.ofType({TypeOf(all[0])})";
        foreach (var operation in Operations(path, all[0], date ?? path)) yield return operation;
        if (all[0] is Date or FhirDateTime or Instant) date = path;
    }

    void Add(string path, Base node)
    {
        if (!byPath.TryGetValue(path, out var all)) byPath[path] = all = [];
        all.Add(node);
        foreach (var (name, child) in node.EnumerateElements())
            foreach (var one in child is Base item ? [item] : (IEnumerable<Base>)child) Add($"{path}.{Name(name)}", one);
    }
}

/// `date` is another path that has dates.
IEnumerable<string> Operations(string path, Base first, string date)
{
    var text = first is PrimitiveType { JsonValue: string value } ? value.Replace("\\", "\\\\").Replace("'", "\\'") : null;
    return first switch
    {
        FhirBoolean => [$"{path}[0].not()", $"{path}[0] and {path}[1]", $"{path}[0] or {path}[1]", $"{path}.where($this)", $"{path} = true"],
        Integer or UnsignedInt or PositiveInt or FhirDecimal =>
            [$"{path}[0] + 1", $"{path}[0] - 0.5", $"{path}[0] * 3", $"{path}[0] / 4", $"-{path}[0]", $"{path}[0] > {path}[1]", $"{path} != 1"],
        Time => [$"{path}[0] < {path}[1]", $"{path}[0] = {path}[1]", $"{path} = '{text}'"],
        Date or FhirDateTime or Instant =>
            [$"{path}[0] < {path}[1]", $"{path}[0] = {path}[1]", $"{path}[0] >= {date}[0]", $"{path}[0] = {date}[0]", $"{path} = '{text}'"],
        PrimitiveType when text is not null =>
            [$"{path} = '{text}'", $"{path}.where($this != '{text}')", $"{path}.join('|')", $"{path}[0] + 'x'", $"{path}[0] <= {path}[1]", $"{path}[0] < 'm'"],
        PrimitiveType => [],
        _ => first.EnumerateElements().Select(e => Name(e.Key))
            .SelectMany(name => new[] { $"{path}.where({name}.exists()).{name}", $"{path}.where({name}.empty()).exists()" }),
    };
}

/// `div` is also an operator.
string Name(string element) => element == "div" ? "`div`" : element;

/// Firely names a part of a resource after it, such as `Patient.contact`.
string TypeOf(Base item) => !item.TypeName.Contains('.') || item.TypeName.StartsWith("System.") ? item.TypeName
    : item is BackboneElement ? "BackboneElement" : "Element";

/// What Firely finds, as `answers.rs` writes it, such as `code final | string A`, or an error.
string Evaluate(CompiledExpression compiled, Resource resource, string path)
{
    try
    {
        return string.Join(" | ", compiled(resource.ToPocoNode(), new FhirEvaluationContext()).Select(node =>
        {
            var item = node.Poco;
            var type = TypeOf(item).Replace("System.", "");
            if (item is not PrimitiveType primitive) return type;
            // `System.DateTime` is like `dateTime`.
            type = char.ToLowerInvariant(type[0]) + type[1..];
            // Firely keeps the zeros of `12500.00 / 4`. We don't, as `docs/spec.md` says.
            var text = path.EndsWith("] / 4") ? Regex.Replace($"{primitive}", @"(\.\d*?)0+$", "$1").TrimEnd('.') : $"{primitive}";
            return primitive.JsonValue is null ? type : $"{type} {text}";
        }));
    }
    catch (Exception e) when (e is InvalidOperationException or FormatException or ArgumentException)
    {
        return "error: " + e.Message;
    }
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
    var answers = JsonDocument.Parse(File.ReadAllBytes(Path.Combine(folder, "answers.json")));
    var found = asked.Zip(answers.RootElement.EnumerateArray(), (q, all) => q.Zip(all.EnumerateArray(), (one, answer) => (one.Index, Answer: answer)));
    return [.. found.SelectMany(f => f).OrderBy(f => f.Index).Select(f => f.Answer)];
}

/// The test's path, where a constant gives each date, as Ironfly doesn't read `@2012-04-15`.
string PathOf(XElement test)
{
    var path = Regex.Replace(test.Element("expression")!.Value,
        @"@(\d{4}(-\d\d(-\d\d)?)?T?|T(?=\d))(\d\d(:\d\d(:\d\d(\.\d+)?)?)?(Z|[+-]\d\d:\d\d)?)?", date =>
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
