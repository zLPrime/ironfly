#!/usr/bin/env dotnet
// Round-trips every official R4 JSON example, and Synthea's sample patients, through Ironfly and Firely:
// `dotnet run tests/examples.cs`. Downloads them into target the first time, and checks their hash.
// Prints UNSETTLED for a file that either rejects or changes, unless it is settled below.
// For a file both read, also compares what each reads from every Observation in it, nested ones too.

#:package Hl7.Fhir.R4@6.10.0
#:include check.cs
#:include firely-round-trip.cs
#:property PublishAot=false

using System.Diagnostics;
using System.Globalization;
using System.IO.Compression;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using M = Hl7.Fhir.Model;

// Each finding, settled against R4. A key names the file and the tool.
var official = new HashSet<string>
{
    // The build's package information, not a resource, so it has no resourceType: https://hl7.org/fhir/R4/json.html#resources
    "package-min-ver.json Ironfly",
    "package-min-ver.json Firely",
    // The id has 67 characters, over 64: https://hl7.org/fhir/R4/datatypes.html#id
    "questionnaireresponse-extensions-QuestionnaireResponse-item-subject.json Ironfly",
    "questionnaireresponse-extensions-QuestionnaireResponse-item-subject.json Firely",
    // "UUIDs in URIs SHALL also be represented in lowercase": https://hl7.org/fhir/R4/datatypes.html#id
    "capabilitystatement-example.json Ironfly",
    "capabilitystatement-example.json Firely",
    "terminologycapabilities-example.json Ironfly",
    "terminologycapabilities-example.json Firely",
    // Codes in CodeSystem v2-0550 end with a no-break space, which is whitespace: https://hl7.org/fhir/R4/datatypes.html#code
    "v2-tables.json Ironfly",
    "v2-tables.json Firely",
    // A div with only whitespace breaks an invariant, which is validation: https://hl7.org/fhir/R4/narrative.html#Narrative
    "activitydefinition-servicerequest-example.json Firely",
    "activitydefinition-supplyrequest-example.json Firely",
    "eventdefinition-example.json Firely",
    "questionnaire-zika-virus-exposure-assessment.json Firely",
    // Whitespace in base64 is significant: https://hl7.org/fhir/R4/json.html#primitive
    "binary-example.json Firely",
    "diagnosticreport-example-gingival-mass.json Firely",
    "media-example.json Firely",
    // Exponents are allowed: https://hl7.org/fhir/R4/datatypes.html#decimal
    "observation-decimal.json Firely",
    // A uri or canonical only has to be a URI without spaces, and these are: https://hl7.org/fhir/R4/datatypes.html#uri
    "codesystem-snomedct.json Firely",
    "valuesets.json Firely",
    "library-zika-virus-intervention-logic.json Firely",
    "messageheader-example.json Firely",
};

// Synthea's sample patients, a Bundle each, and their hospitals and practitioners: https://synthea.mitre.org/downloads
var synthea = new HashSet<string>();

var failed = await RoundTripAll("https://hl7.org/fhir/R4/examples-json.zip",
    "5b3da7fe910fcd20470d63365317bde3b230118844b8adf77e629fc55ebe2f28", "r4/examples-json.zip", "", official);
failed |= await RoundTripAll("https://synthetichealth.github.io/synthea-sample-data/downloads/synthea_sample_data_fhir_r4_nov2021.zip",
    "6d3c5433bcae4791bc5c30469d1445b430fb4894d5c13bda15fee0584bbd7778", "synthea/synthea_sample_data_fhir_r4_nov2021.zip", "fhir", synthea);
return failed;

/// `inside` is the folder in the zip that holds the files.
async Task<int> RoundTripAll(string url, string sha256, string name, string inside, HashSet<string> settled)
{
    var zip = Path.GetFullPath(Path.Combine(Check.Tests, "../target", name));
    if (!File.Exists(zip))
    {
        Directory.CreateDirectory(Path.GetDirectoryName(zip)!);
        using var http = new HttpClient();
        // hl7.org refuses a request without one.
        http.DefaultRequestHeaders.UserAgent.ParseAdd("ironfly-tests");
        File.WriteAllBytes(zip, await http.GetByteArrayAsync(url));
    }
    using (var stream = File.OpenRead(zip))
    {
        if (Convert.ToHexStringLower(SHA256.HashData(stream)) != sha256)
        {
            Console.WriteLine($"{zip} is not {url} as pinned. Delete it to download it again.");
            return 1;
        }
    }
    var unzipped = Path.ChangeExtension(zip, null);
    if (Directory.Exists(unzipped)) Directory.Delete(unzipped, recursive: true);
    ZipFile.ExtractToDirectory(zip, unzipped);
    var folder = Path.Combine(unzipped, inside);

    // Ironfly prints `FAIL  file: why` for each file that doesn't round-trip.
    var log = Ironfly(folder);
    // Without its summary, it didn't run, such as when it doesn't build.
    if (!Regex.IsMatch(log, @"^\d+ passed, \d+ failed$", RegexOptions.Multiline))
    {
        Console.WriteLine(log);
        return 1;
    }
    var ironfly = Regex.Matches(log, @"^FAIL  (.+?): (.*)$", RegexOptions.Multiline)
        .ToDictionary(m => m.Groups[1].Value, m => m.Groups[2].Value);
    // And `file: Observation ...` for each Observation.
    var values = Regex.Matches(Ironfly("--extract", folder), @"^(.+?): (Observation .*)$", RegexOptions.Multiline)
        .ToLookup(m => m.Groups[1].Value, m => m.Groups[2].Value);

    var files = Directory.GetFiles(folder, "*.json")
        .Order(StringComparer.Ordinal)
        .Select(path => Path.GetFileName(path))
        .Select(file => (file, Findings(file)))
        .ToList();
    return Check.Report(files, settled);

    List<(string Key, string Text)> Findings(string file)
    {
        var found = new List<(string Key, string Text)>();
        if (ironfly.TryGetValue(file, out var why)) found.Add(($"{file} Ironfly", why));
        var firely = Firely.RoundTrip(File.ReadAllBytes(Path.Combine(folder, file)), out var resource);
        if (firely != "ok") found.Add(($"{file} Firely", firely));
        if (found.Count > 0) return found;

        var ours = values[file].Order(StringComparer.Ordinal).ToList();
        var theirs = Observations(resource!).Order(StringComparer.Ordinal).ToList();
        if (!ours.SequenceEqual(theirs))
        {
            var text = string.Join("", ours.Except(theirs).Select(line => $"\n  Ironfly: {line}"))
                + string.Join("", theirs.Except(ours).Select(line => $"\n  Firely:  {line}"));
            found.Add(($"{file} values", text));
        }
        return found;
    }
}

string Ironfly(params string[] args)
{
    var start = new ProcessStartInfo("cargo", ["test", "--quiet", "--release", "--test", "corpus", "--", .. args])
    {
        WorkingDirectory = Path.GetDirectoryName(Check.Tests),
        RedirectStandardOutput = true,
    };
    using var cargo = Process.Start(start)!;
    var log = cargo.StandardOutput.ReadToEnd();
    cargo.WaitForExit();
    return log;
}

/// The same line as `cargo test --test corpus -- --extract` prints, for each Observation in `node` and inside it.
IEnumerable<string> Observations(M.Base node)
{
    if (node is M.Observation o)
    {
        var codes = string.Join(",", (o.Code?.Coding ?? []).Select(c => $"{c.System}|{c.Code}"));
        var value = o.Value switch
        {
            M.Quantity q => $"Quantity {q.Value?.ToString(CultureInfo.InvariantCulture)} {q.Unit}",
            null => "",
            var v => v.TypeName,
        };
        var effective = o.Effective switch
        {
            M.FhirDateTime d => "dateTime " + (d.TryToSystemDateTime(out var date) ? Date(date) : ""),
            M.Instant i => "instant " + (i.TryToSystemDateTime(out var date) ? Date(date) : ""),
            null => "",
            var e => e.TypeName + " ",
        };
        yield return $"Observation code={codes} value={value} effective={effective} subject={o.Subject?.Reference}";
    }
    foreach (var (_, child) in node.EnumerateElements())
    {
        var children = child switch { IEnumerable<M.Base> list => list, M.Base one => [one], _ => [] };
        foreach (var line in children.SelectMany(Observations)) yield return line;
    }
}

/// `2016 3 28 9 30 10 250 60`, with `-` for what the text doesn't have.
string Date(Hl7.Fhir.ElementModel.Types.DateTime d) =>
    string.Join(" ", new[] { d.Years, d.Months, d.Days, d.Hours, d.Minutes, d.Seconds, d.Millis, (int?)d.Offset?.TotalMinutes }
        .Select(n => n?.ToString(CultureInfo.InvariantCulture) ?? "-"));
