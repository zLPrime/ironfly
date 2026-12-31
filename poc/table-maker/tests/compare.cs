#!/usr/bin/env dotnet
// Compares the table maker with the tools of `poc/table-maker/tools.txt`: `dotnet run poc/table-maker/tests/compare.cs`.
// Runs SQL on FHIR's tests, our cases and three views of the official R4 examples through each.
// Then prints what the reports in `poc/table-maker/reports.txt` say about the same tests, and writes ours.
// Downloads the tests, examples and reports into target the first time, and checks their hash.
// Prints UNSETTLED for a test that a tool fails, or examples that give other rows, unless it is settled below.

#:include ../../../tests/check.cs
#:include ../../../tests/suite.cs
#:property PublishAot=false

using System.Diagnostics;
using System.Globalization;
using System.IO.Compression;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

// Each finding, settled against the specification.
var settled = new HashSet<string>
{
    // The columns of nested selects come after those around them, and those of `unionAll` last:
    // https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#column-ordering
    """basic.json: column ordering sof-js""",
    """column order sof-js""",
    // The library that it uses for FHIRPath lacks these functions. The tests expect them:
    // https://github.com/FHIR/sql-on-fhir.js/blob/main/tests/fn_boundary.json
    """fn_boundary.json: decimal lowBoundary sof-js""",
    """fn_boundary.json: decimal highBoundary sof-js""",
    """fn_boundary.json: datetime lowBoundary sof-js""",
    """fn_boundary.json: datetime highBoundary sof-js""",
    """fn_boundary.json: date lowBoundary sof-js""",
    """fn_boundary.json: date highBoundary sof-js""",
    """fn_boundary.json: time lowBoundary sof-js""",
    """fn_boundary.json: time highBoundary sof-js""",
    // A given name without a text, but with an id, is an element too, so there are two: https://hl7.org/fhir/R4/json.html#null
    """cases.txt: Patient {"column":[{"name":"g","path":"name.given","collection":true}]} | Patient "name":[{"given":["Peter",null],"_given":[null,{"id":"a"}]}] sof-js""",
    // "Implementations should report an error if the returned type does not match the type set here,
    // or if a non-primitive type is returned but this field is unset": https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition-definitions.html#ViewDefinition.select.column.type
    """cases.txt: Patient n = name | Patient "name":[{"family":"A"}] sof-js""",
    """cases.txt: Patient c = contact | Patient "contact":[{"gender":"male"}] sof-js""",
    """cases.txt: Patient c = contained | Patient "contained":[{"resourceType":"Patient","id":"a"}] sof-js""",
    """cases.txt: Patient {"column":[{"name":"v","path":"gender","type":"integer"}]} | Patient "gender":"male" sof-js""",
    """cases.txt: Patient {"column":[{"name":"v","path":"multipleBirth","type":"boolean"}]} | Patient "multipleBirthInteger":2 sof-js""",
    """cases.txt: Observation {"column":[{"name":"v","path":"value.value","type":"integer"}]} | Observation "valueQuantity":{"value":2.0} sof-js""",
    """cases.txt: Patient {"column":[{"name":"v","path":"id","type":"HumanName"}]} | Patient sof-js""",
    """cases.txt: Patient {"column":[{"name":"v","path":"id","type":"strin"}]} | Patient sof-js""",
    // The same: an integer isn't a string.
    """cases.txt: Patient {"forEachOrNull":"name","column":[{"name":"i","path":"%rowIndex","type":"string"}]} | Patient sof-js""",
    // Two values where one boolean is expected are an error in FHIRPath: https://hl7.org/fhirpath/N1/#singleton-evaluation-of-collections
    """cases.txt: Patient id with "where":[{"path":"communication.preferred"}] | Patient "communication":[{"language":{"text":"a"},"preferred":true},{"language":{"text":"b"},"preferred":true}] sof-js""",
    // An element needs a value or children, so `{}` isn't valid, and nothing says what it means (`ele-1`):
    // https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition-definitions.html#ViewDefinition.select
    """cases.txt: Patient id; {} | Patient "id":"1" sof-js""",
    """cases.txt: Patient {} | Patient sof-js""",
    // One row of nulls, without looking into the nested selects: https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#processs-n-recursive-step
    """cases.txt: Patient id; {"forEachOrNull":"name","column":[{"name":"i","path":"%rowIndex"},{"name":"j","path":"%rowIndex + 1"},{"name":"a","path":"'A'"},{"name":"l","path":"given","collection":true}],"select":[{"forEach":"given","column":[{"name":"g","path":"$this"}]}],"unionAll":[{"column":[{"name":"u","path":"'1'"}]},{"column":[{"name":"u","path":"'2'"}]}]} | Patient "id":"1" sof-js""",
    // By the same algorithm, this never ends, as each `'a'` has an `'a'`. It leaves out what isn't an object.
    """cases.txt: Patient {"repeat":["name","'a'"],"column":[{"name":"i","path":"'x'"}]} | Patient sof-js""",
    // `ofType` is for any collection, not only for `value[x]`: https://hl7.org/fhirpath/N1/#oftypetype-type-specifier-collection
    """cases.txt: Bundle type; {"forEach":"entry.resource.ofType(Patient)","column":[{"name":"key","path":"getResourceKey()"}]} | Bundle "type":"collection","entry":[{"resource":{"resourceType":"Patient","id":"1"}}] sof-js""",
    // A reference that isn't supported or can't be resolved "SHALL return the empty collection", and any key has to equal
    // the `getResourceKey()` of the resource. It gives the last part of any text, even `#p1` and `urn:uuid:…`, or throws without one:
    // https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#getreferencekeyresource-type-specifier--keytype
    // What a reference and an id look like: https://hl7.org/fhir/R4/references.html#literal, https://hl7.org/fhir/R4/datatypes.html#id
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Observation "subject":{"reference":"#p1"} sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Observation "subject":{"reference":"urn:uuid:c757873d-ec9a-4326-a141-556f43239520"} sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Observation "subject":{"reference":"Patient?identifier=http://example.org/Patient/5"} sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Observation "subject":{"reference":"Nonsense/23"} sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Observation "subject":{"reference":"Patient/a_b"} sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Observation "subject":{"reference":"23"} sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Observation "subject":{"reference":"folder/Patient/23"} sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Observation "subject":{"reference":"/Patient/23"} sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Observation "subject":{"reference":"http:///Patient/23"} sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Observation "subject":{"reference":"Patient/23/_history/2/Observation/5"} sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Observation "subject":{"display":"Peter"} sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Bundle "type":"collection","entry":[{"fullUrl":"urn:uuid:c757873d-ec9a-4326-a141-556f43239520","resource":{"resourceType":"Patient","id":"23"}},{"resource":{"resourceType":"Observation","subject":{"reference":"urn:uuid:c757873d-ec9a-4326-a141-556f43239520"}}}] sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Bundle "type":"collection","entry":[{"fullUrl":"urn:uuid:c757873d-ec9a-4326-a141-556f43239520","resource":{"resourceType":"Group","id":"23"}},{"resource":{"resourceType":"Observation","subject":{"reference":"urn:uuid:c757873d-ec9a-4326-a141-556f43239520"}}}] sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Bundle "type":"collection","entry":[{"fullUrl":"urn:uuid:c757873d-ec9a-4326-a141-556f43239520","resource":{"resourceType":"Patient","id":"1"}},{"fullUrl":"urn:uuid:c757873d-ec9a-4326-a141-556f43239520","resource":{"resourceType":"Patient","id":"2"}},{"fullUrl":"urn:uuid:c757873d-ec9a-4326-a141-556f43239520","resource":{"resourceType":"Patient","id":"2"}},{"resource":{"resourceType":"Observation","subject":{"reference":"urn:uuid:c757873d-ec9a-4326-a141-556f43239520"}}}] sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Bundle "type":"history","entry":[{"fullUrl":"urn:uuid:c757873d-ec9a-4326-a141-556f43239520","resource":{"resourceType":"Patient","id":"1"}},{"fullUrl":"urn:uuid:c757873d-ec9a-4326-a141-556f43239520","resource":{"resourceType":"Patient","id":"1"}},{"resource":{"resourceType":"Observation","subject":{"reference":"urn:uuid:c757873d-ec9a-4326-a141-556f43239520"}}}] sof-js""",
    """cases.txt: Observation any = subject.getReferenceKey(); patient = subject.getReferenceKey(Patient) | Bundle "type":"collection","entry":[{"fullUrl":"urn:uuid:c757873d-ec9a-4326-a141-556f43239520","resource":{"resourceType":"Patient"}},{"resource":{"resourceType":"Observation","subject":{"reference":"urn:uuid:c757873d-ec9a-4326-a141-556f43239520"}}}] sof-js""",
    // It is "invoked at the root of a FHIR Resource": https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#getresourcekey--keytype
    """cases.txt: Patient k = name.getResourceKey() | Patient "name":[{"family":"A"}] sof-js""",
    // Not an integer or a date of R4: https://hl7.org/fhir/R4/datatypes.html#integer, https://hl7.org/fhir/R4/datatypes.html#date
    """cases.txt: Patient c = %c with "constant":[{"name":"c","valueInteger":2147483648}] | Patient sof-js""",
    """cases.txt: Patient id with "constant":[{"name":"c","valueDate":"yesterday"}] | Patient sof-js""",
    // Nothing says which of the two counts, so we don't guess: https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#using-constants
    """cases.txt: Patient id with "constant":[{"name":"c","valueCode":"a"},{"name":"c","valueCode":"b"}] | Patient sof-js""",
    // The name is taken: https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#behaviour
    """cases.txt: Patient id with "constant":[{"name":"rowIndex","valueInteger":5}] | Patient sof-js""",
    // R4 has no such resource: https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition-definitions.html#ViewDefinition.resource
    """cases.txt: {"resource":"Pateint","select":[{"column":[{"name":"id","path":"id"}]}]} | Patient "id":"1" sof-js""",
    // All of these are elements of a view: https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition-definitions.html#ViewDefinition.title
    """cases.txt: Patient id with "fhirVersion":["5.0.0","4.0"],"title":"Ids","_title":{"id":"a"},"status":"retired","profile":["http://example.org/x"] | Patient "id":"1" sof-js""",
    // A name has to match `^[A-Za-z][A-Za-z0-9_]*$` (`sql-name`):
    // https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition-definitions.html#ViewDefinition.select.column.name
    """cases.txt: Patient id with "name":"first name" | Patient sof-js""",
    """cases.txt: Patient {"column":[{"name":"1st","path":"id"}]} | Patient sof-js""",
    // R4 has no such element. FHIRPath lets a strict implementation report that: https://hl7.org/fhirpath/N1/#type-safety-and-strict-evaluation
    """cases.txt: Patient {"column":[{"name":"n","path":"name.nmae"}]} | Patient sof-js""",
    """cases.txt: Patient {"repeat":["item","nmae"]} | Patient sof-js""",
    """cases.txt: Patient id with "where":[{"path":"nmae"}] | Patient sof-js""",
    // Names "must not have any duplicates": https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition-definitions.html#ViewDefinition.select.column.name
    """cases.txt: Patient id; {"forEach":"name","select":[{"column":[{"name":"id","path":"family"}]}]} | Patient sof-js""",
    // Only one of them is allowed (`sql-expressions`): https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition-definitions.html#ViewDefinition.select
    """cases.txt: Patient {"forEach":"name","repeat":["item"]} | Patient sof-js""",
    """cases.txt: Patient {"forEach":"name","forEachOrNull":"name"} | Patient sof-js""",
    // The parts need the same columns, of the same types: https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#column-types, https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#unions
    """cases.txt: Patient {"unionAll":[{"column":[{"name":"a","path":"id","type":"string"}]},{"column":[{"name":"a","path":"id","type":"integer"}]}]} | Patient sof-js""",
    """cases.txt: Patient {"unionAll":[{"column":[{"name":"a","path":"id"}]},{}]} | Patient sof-js""",
    // The values have to be of the same types. Nothing says what a type or `collection` that only some parts have means for that, so we demand it of all:
    // https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#unions
    """cases.txt: Patient {"unionAll":[{"column":[{"name":"a","path":"id"}]},{"column":[{"name":"a","path":"id","collection":true}]}]} | Patient sof-js""",
    """cases.txt: Patient {"unionAll":[{"column":[{"name":"a","path":"id"}]},{"column":[{"name":"a","path":"multipleBirth","type":"integer"}]}]} | Patient sof-js""",
    """cases.txt: Patient {"unionAll":[{"column":[{"name":"a","path":"multipleBirth","type":"integer"}]},{"column":[{"name":"a","path":"gender"}]}]} | Patient sof-js""",
    // It isn't a ViewDefinition: https://build.fhir.org/ig/HL7/sql-on-fhir/en/changes.html#existing-viewdefinitions
    """cases.txt: {"resourceType":"http://example.org/ViewDefinition","resource":"Patient","select":[{"column":[{"name":"id","path":"id"}]}]} | Patient sof-js""",
    // Here the specification allows what it does, and Ironfly is stricter, as poc/table-maker/README.md says.
    // Nothing found if the reference "is not of the expected type". We report a type that no reference can have:
    // https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition.html#getreferencekeyresource-type-specifier--keytype
    """cases.txt: Observation k = subject.getReferenceKey(Quantity) | Observation "subject":{"reference":"Patient/1"} sof-js""",
    // It lists `valueInteger64`. R4 has no such type, so we know no values of it:
    // https://build.fhir.org/ig/HL7/sql-on-fhir/en/StructureDefinition-ViewDefinition-definitions.html#ViewDefinition.constant.value[x]
    """cases.txt: Patient c = %c with "constant":[{"name":"c","valueInteger64":"5"}] | Patient sof-js""",
    // Not valid R4, so it isn't a resource: https://hl7.org/fhir/R4/patient.html
    """cases.txt: Patient id | Patient "active":"yes","nmae":"A" sof-js""",
};

var source = await Suite.Download("https://github.com/FHIR/sql-on-fhir.js/archive/7fba7909f34b090059e2e715ee7e30df30fa7f9c.zip",
    "bf99ab3877acf7f2d09dd4ac4f79c921538c447e6837b123dababbd037845938", "sql-on-fhir/source.zip");
var examples = await Suite.Download("https://hl7.org/fhir/R4/examples-json.zip",
    "5b3da7fe910fcd20470d63365317bde3b230118844b8adf77e629fc55ebe2f28", "r4/examples-json.zip");
if (source is null || examples is null) return 1;
var root = Path.GetDirectoryName(Check.Tests)!;
var target = Path.Combine(root, "target/table-maker");
var work = Path.Combine(target, "work");
if (Directory.Exists(work)) Directory.Delete(work, recursive: true);
Directory.CreateDirectory(work);

// Ironfly first: with the examples, the others are compared with it.
if (!Prepare("cargo build --quiet --release --bin tabulate")) return 1;
var tools = new List<(string Name, Func<string, string[], Result> Run)> { ("ironfly", Ironfly) };
foreach (var fields in Table("tools.txt"))
{
    if (!Prepare(fields[1])) return 1;
    tools.Add((fields[0], Tool(fields[2])));
}

var tests = new List<Test>();
using (var zip = ZipFile.OpenRead(source))
    foreach (var entry in zip.Entries.Where(e => Regex.IsMatch(e.FullName, @"^[^/]+/tests/[^/]+\.json$")).OrderBy(e => e.Name, StringComparer.Ordinal))
    {
        var file = JsonDocument.Parse(Text(entry)).RootElement;
        string[] resources = [.. file.GetProperty("resources").EnumerateArray().Select(OneLine)];
        foreach (var test in file.GetProperty("tests").EnumerateArray())
            tests.Add(new(entry.Name, test.GetProperty("title").GetString()!, OneLine(test.GetProperty("view")), resources,
                test.TryGetProperty("expect", out var rows) ? [.. rows.EnumerateArray()] : null,
                test.TryGetProperty("expectColumns", out var columns) ? [.. columns.EnumerateArray().Select(c => c.GetString()!)] : null));
    }
var official = tests.Count;
tests.AddRange(Cases());

var findings = tests.Select(test => (File: $"{test.File}: {test.Title}", Found: new List<(string Key, string Text)>())).ToList();
var failed = tools.ToDictionary(tool => tool.Name, _ => new HashSet<Test>());
// Our cases and examples whose rows are right, but with the columns in another order. One finding for each tool, as the reason is the same.
// In SQL on FHIR's tests, only `expectColumns` says something about the order.
var reordered = tools.ToDictionary(tool => tool.Name, _ => 0);
foreach (var (tool, run) in tools)
{
    var results = new Result[tests.Count];
    // Ironfly runs once for each test. Another tool answers one after the other.
    Parallel.For(0, tests.Count, new() { MaxDegreeOfParallelism = tool == "ironfly" ? 8 : 1 },
        i => results[i] = run(tests[i].View, tests[i].Resources));
    foreach (var (i, test) in tests.Index())
    {
        if (Why(test, results[i]) is { } why)
        {
            failed[tool].Add(test);
            findings[i].Found.Add(($"{findings[i].File} {tool}", why));
        }
        else if (i >= official && IsReordered(test.Rows, results[i].Rows)) reordered[tool]++;
    }
}

// Each kind of select, and the keys, on data that nobody wrote for this.
(string Type, string View)[] views =
[
    ("Patient", """
        {"resource":"Patient","select":[
          {"column":[{"name":"id","path":"getResourceKey()"},{"name":"gender","path":"gender"},{"name":"born","path":"birthDate"}]},
          {"forEach":"name","column":[{"name":"family","path":"family"},{"name":"given","path":"given","collection":true}]},
          {"forEachOrNull":"telecom","column":[{"name":"system","path":"system"},{"name":"value","path":"value"}]}]}
        """),
    ("Observation", """
        {"resource":"Observation","where":[{"path":"status = 'final'"}],"select":[
          {"column":[{"name":"id","path":"getResourceKey()"},{"name":"patient","path":"subject.getReferenceKey(Patient)"},
            {"name":"code","path":"code.coding.first().code"},{"name":"time","path":"effective.ofType(dateTime)"}]},
          {"unionAll":[
            {"column":[{"name":"amount","path":"value.ofType(Quantity).value"},{"name":"unit","path":"value.ofType(Quantity).unit"}]},
            {"forEach":"component","column":[{"name":"amount","path":"value.ofType(Quantity).value"},{"name":"unit","path":"value.ofType(Quantity).unit"}]}]}]}
        """),
    ("Questionnaire", """
        {"resource":"Questionnaire","select":[
          {"column":[{"name":"id","path":"getResourceKey()"}]},
          {"repeat":["item"],"column":[{"name":"n","path":"%rowIndex"},{"name":"link","path":"linkId"},{"name":"text","path":"text"}]}]}
        """),
];
var time = tools.ToDictionary(tool => tool.Name, _ => TimeSpan.Zero);
var (resourceCount, rowCount) = (0, 0);
using (var zip = ZipFile.OpenRead(examples))
{
    var jsons = zip.Entries.Select(Text).Select(json => JsonDocument.Parse(json, new() { MaxDepth = 100 }).RootElement)
        .Where(json => json.TryGetProperty("resourceType", out _)).ToLookup(json => json.GetProperty("resourceType").GetString()!);
    foreach (var (type, view) in views)
    {
        string[] resources = [.. jsons[type].Select(OneLine)];
        resourceCount += resources.Length;
        var results = new Dictionary<string, Result>();
        foreach (var (tool, run) in tools)
        {
            var clock = Stopwatch.StartNew();
            results[tool] = run(view.ReplaceLineEndings(" "), resources);
            time[tool] += clock.Elapsed;
        }
        var expected = results["ironfly"].Rows;
        rowCount += expected?.Length ?? 0;
        var name = $"examples of {type}";
        var found = new List<(string Key, string Text)>();
        // Without its rows, there is nothing to compare with.
        if (expected is null) found.Add(($"{name} ironfly", $"error: {results["ironfly"].Error}"));
        else
            foreach (var (tool, _) in tools.Skip(1))
                if (Why(new("", "", "", [], expected, null), results[tool]) is { } why) found.Add(($"{name} {tool}", why));
                else if (IsReordered(expected, results[tool].Rows)) reordered[tool]++;
        findings.Add((name, found));
    }
}

findings.Add(("column order", [.. reordered.Where(tool => tool.Value > 0).Select(tool => ($"column order {tool.Key}", $"another one in {tool.Value} results"))]));

var exitCode = Check.Report(findings, settled, "tests");
Console.WriteLine($"\n{"",-44}{string.Concat(tools.Select(t => $"{t.Name,10}"))}");
Row($"{official} tests of SQL on FHIR passed", t => $"{official - failed[t].Count(test => tests.IndexOf(test) < official)}");
Row($"{tests.Count - official} of our cases passed", t => $"{tests.Count - official - failed[t].Count(test => tests.IndexOf(test) >= official)}");
Row($"{rowCount} rows of {resourceCount} official examples", t => $"{time[t].TotalSeconds:N2} s");
WriteOurs();
await Published();
return exitCode;

void Row(string name, Func<string, string> value) =>
    Console.WriteLine($"{name,-44}{string.Concat(tools.Select(t => $"{value(t.Name),10}"))}");

// What other implementations say about the tests of SQL on FHIR. Nothing depends on it, so one that has changed, or can't be reached, fails nothing.
async Task Published()
{
    var ours = tests.Take(official).Select(test => (test.File, test.Title)).ToHashSet();
    Console.WriteLine($"\n{"Published reports",-20}{"passed",8}{"failed",8}{"not in it",11}{"other tests",13}");
    foreach (var fields in Table("reports.txt"))
    {
        var path = await Download(fields[2], fields[1], $"table-maker/reports/{fields[0]}.json");
        if (path is null) continue;
        var results = new Dictionary<(string, string), bool>();
        foreach (var file in JsonDocument.Parse(File.ReadAllBytes(path)).RootElement.EnumerateObject())
            foreach (var test in file.Value.GetProperty("tests").EnumerateArray())
                results[(file.Name, test.TryGetProperty("name", out var name) ? name.GetString()! : "")] =
                    test.GetProperty("result").GetProperty("passed").GetBoolean();
        var known = results.Where(result => ours.Contains(result.Key)).ToList();
        var good = known.Count(result => result.Value);
        Console.WriteLine($"{fields[0],-20}{good,8}{known.Count - good,8}{official - known.Count,11}{results.Count - known.Count,13}");
    }
}

static async Task<string?> Download(string url, string sha256, string name)
{
    try { return await Suite.Download(url, sha256, name); }
    catch (Exception e) when (e is HttpRequestException or TaskCanceledException)
    {
        Console.WriteLine($"{url}: {e.Message}");
        return null;
    }
}

// In the format of https://github.com/FHIR/sql-on-fhir.js#generate-a-test-report: each file, and its tests in order, as its page only counts them.
void WriteOurs()
{
    var report = tests.Take(official).GroupBy(test => test.File).ToDictionary(file => file.Key, file => new
    {
        tests = file.Select(test => new { name = test.Title, result = new { passed = !failed["ironfly"].Contains(test) } }),
    });
    var path = Path.Combine(target, "test_report.json");
    File.WriteAllText(path, JsonSerializer.Serialize(report, new JsonSerializerOptions { WriteIndented = true, NewLine = "\n" }));
    Console.WriteLine($"\nOurs is in {path}");
}

// `tabulate`, as a user would run it.
Result Ironfly(string view, string[] resources)
{
    var folder = Directory.CreateDirectory(Path.Combine(work, Guid.NewGuid().ToString())).FullName;
    File.WriteAllText(Path.Combine(folder, "view.json"), view);
    File.WriteAllLines(Path.Combine(folder, "in.ndjson"), resources);
    using var process = Start("target/release/tabulate -i in.ndjson -o out.ndjson -v view.json", folder);
    var error = process.StandardError.ReadToEnd();
    process.WaitForExit();
    // Any other code is a crash, not an error that a test can expect.
    if (process.ExitCode is not (0 or 1 or 2)) throw new InvalidOperationException($"{view}\n{error}");
    return process.ExitCode == 0
        ? new([.. File.ReadLines(Path.Combine(folder, "out.ndjson")).Select(row => JsonDocument.Parse(row).RootElement)], null)
        : new(null, error.Trim());
}

// A command that answers each line with a line.
Func<string, string[], Result> Tool(string command)
{
    var process = Start(command, root);
    // Only of interest if it ends.
    var log = process.StandardError.ReadToEndAsync();
    return (view, resources) =>
    {
        string? line = null;
        try
        {
            process.StandardInput.WriteLine($$"""{"view":{{view}},"resources":[{{string.Join(",", resources)}}]}""");
            process.StandardInput.Flush();
            var reading = process.StandardOutput.ReadLineAsync();
            if (reading.Wait(TimeSpan.FromMinutes(1))) line = reading.Result;
            else process.Kill(entireProcessTree: true);
        }
        catch (IOException) { } // It has ended before.
        if (line is null) throw new InvalidOperationException($"{command}\ngave no answer to {view}\n{log.Result}");
        var answer = JsonDocument.Parse(line).RootElement;
        return answer.TryGetProperty("rows", out var rows) ? new([.. rows.EnumerateArray()], null) : new(null, answer.GetProperty("error").GetString());
    };
}

bool Prepare(string command)
{
    using var process = Start(command, root);
    var output = process.StandardOutput.ReadToEndAsync();
    var error = process.StandardError.ReadToEndAsync();
    process.WaitForExit();
    if (process.ExitCode != 0) Console.WriteLine($"{command}\n{output.Result}{error.Result}");
    return process.ExitCode == 0;
}

Process Start(string command, string folder)
{
    var words = command.Split(' ', StringSplitOptions.RemoveEmptyEntries);
    // `target/…` is a path, `docker` a program.
    return Process.Start(new ProcessStartInfo(words[0].Contains('/') ? Path.Combine(root, words[0]) : words[0], words[1..])
    {
        WorkingDirectory = folder,
        RedirectStandardInput = true,
        RedirectStandardOutput = true,
        RedirectStandardError = true,
        StandardInputEncoding = new UTF8Encoding(false),
        StandardOutputEncoding = Encoding.UTF8,
        StandardErrorEncoding = Encoding.UTF8,
    })!;
}

IEnumerable<string[]> Table(string file) => File.ReadLines(Path.Combine(root, "poc/table-maker", file))
    .Where(line => line != "" && !line.StartsWith('#'))
    .Select(line => line.Split('|', StringSplitOptions.TrimEntries));

// `cases.txt`, read as in `views.rs`, without the CSV, which only Ironfly writes.
List<Test> Cases()
{
    var cases = new List<Test>();
    var (view, title, input) = ("", "", "");
    foreach (var text in File.ReadAllText(Path.Combine(root, "poc/table-maker/tests/cases.txt")).Split("\n\n"))
    {
        var (kind, rows) = ("", new List<JsonElement>());
        foreach (var line in text.Split('\n').Where(line => line != "" && !line.StartsWith('#')))
        {
            var value = line.Contains(' ') ? line[line.IndexOf(' ')..].TrimStart() : "";
            switch (line.Split(' ')[0])
            {
                case "view":
                    var (type, selects) = Halves(value, " ");
                    view = $$"""{"resource":"{{type}}","select":[{{string.Join(",", selects.Split("; ").Select(Select))}}]}""";
                    (title, input) = (value, "Patient");
                    break;
                case "with":
                    view = $$"""{{{value}},{{view[1..]}}""";
                    title += $" with {value}";
                    break;
                case "json":
                    (view, title) = (value, value);
                    break;
                case "in":
                    input = value;
                    break;
                case "row":
                    rows.Add(JsonDocument.Parse(value).RootElement);
                    kind = "row";
                    break;
                case var other:
                    kind = other;
                    break;
            }
        }
        if (kind is "" or "csv") continue;
        var (name, properties) = Halves(input, " ");
        var resource = $$"""{"resourceType":"{{name}}"{{(properties == "" ? "" : ",")}}{{properties}}}""";
        cases.Add(new("cases.txt", $"{title} | {input}", view, [resource], kind == "error" ? null : [.. rows], null));
    }
    return cases;

    static string Select(string text)
    {
        if (text.StartsWith('{')) return text;
        var (name, path) = Halves(text, " = ");
        return $$"""{"column":[{"name":"{{name}}","path":"{{(path == "" ? name : path)}}"}]}""";
    }

    static (string, string) Halves(string text, string separator) =>
        text.Split(separator, 2) is [var first, var second] ? (first, second) : (text, "");
}

// Without the byte order mark that some start with, which JSON must not have.
static string Text(ZipArchiveEntry entry)
{
    using var reader = new StreamReader(entry.Open());
    return reader.ReadToEnd();
}

// As written, so that `75.50` stays. A line break in a text is `\n`, so these are only between values.
static string OneLine(JsonElement json) => json.GetRawText().ReplaceLineEndings(" ");

static bool IsReordered(JsonElement[]? expected, JsonElement[]? got) =>
    expected is [var a, ..] && got is [var b, ..] && !Names(a).SequenceEqual(Names(b));

static IEnumerable<string> Names(JsonElement row) => row.EnumerateObject().Select(column => column.Name);

// Why the result isn't what the test expects, or null.
static string? Why(Test test, Result result)
{
    if (test.Rows is null) return result.Rows is null ? null : "no error";
    if (result.Rows is null) return $"error: {Regex.Replace(result.Error!, @"\s+", " ")}";
    // Rows in any order, but each as often as expected.
    var (missing, extra) = (test.Rows.Select(Plain).ToList(), new List<string>());
    foreach (var row in result.Rows.Select(Plain))
        if (!missing.Remove(row)) extra.Add(row);
    if (missing.Count + extra.Count > 0) return $"{Short(extra)} instead of {Short(missing)}";
    return test.Columns is not null && result.Rows is [var first, ..] && !Names(first).SequenceEqual(test.Columns)
        ? $"columns {string.Join(",", Names(first))} instead of {string.Join(",", test.Columns)}"
        : null;

    static string Short(List<string> rows)
    {
        var text = rows.Count == 0 ? "nothing" : string.Join(" ", rows);
        return text.Length > 200 ? $"{text[..200]}… ({rows.Count} rows)" : text;
    }
}

// The same text for what counts as the same: properties in any order, and `75.50` as `75.5`, as JavaScript reads it.
// `cargo test` compares the digits of Ironfly's.
static string Plain(JsonElement json) => json.ValueKind switch
{
    JsonValueKind.Object => "{" + string.Join(",", json.EnumerateObject().OrderBy(p => p.Name, StringComparer.Ordinal).Select(p => $"\"{p.Name}\":{Plain(p.Value)}")) + "}",
    JsonValueKind.Array => "[" + string.Join(",", json.EnumerateArray().Select(Plain)) + "]",
    JsonValueKind.String => $"\"{json.GetString()}\"",
    JsonValueKind.Number => json.GetDouble().ToString(CultureInfo.InvariantCulture),
    _ => json.GetRawText(),
};

// `Rows` is null if it must be an error. `Columns` is their order, if that counts.
record Test(string File, string Title, string View, string[] Resources, JsonElement[]? Rows, string[]? Columns);

record Result(JsonElement[]? Rows, string? Error);
