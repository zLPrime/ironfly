#!/usr/bin/env dotnet
// Round-trips every official R4 JSON example through Ironfly and Firely: `dotnet run tests/examples.cs`.
// Downloads them into target/r4 the first time, and checks their hash.
// Prints DIFF for a file that either rejects or changes, unless it is settled below.

#:package Hl7.Fhir.R4@6.10.0
#:include check.cs
#:include firely-round-trip.cs
#:property PublishAot=false

using System.Diagnostics;
using System.IO.Compression;
using System.Security.Cryptography;
using System.Text.RegularExpressions;

const string Url = "https://hl7.org/fhir/R4/examples-json.zip";
const string Sha256 = "5b3da7fe910fcd20470d63365317bde3b230118844b8adf77e629fc55ebe2f28";

// Each finding, settled against R4. A key names the file and the tool.
var settled = new HashSet<string>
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
    // Firely is right: codes end with a no-break space, which is whitespace: https://hl7.org/fhir/R4/datatypes.html#code
    // Ironfly keeps resources inside a Bundle as raw JSON until stage 8.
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

var zip = Path.GetFullPath(Path.Combine(Check.Tests, "../target/r4/examples-json.zip"));
if (!File.Exists(zip))
{
    Directory.CreateDirectory(Path.GetDirectoryName(zip)!);
    using var http = new HttpClient();
    // hl7.org refuses a request without one.
    http.DefaultRequestHeaders.UserAgent.ParseAdd("ironfly-tests");
    File.WriteAllBytes(zip, await http.GetByteArrayAsync(Url));
}
if (Convert.ToHexStringLower(SHA256.HashData(File.ReadAllBytes(zip))) != Sha256)
{
    Console.WriteLine($"{zip} is not {Url} as pinned. Delete it to download it again.");
    return 1;
}
var folder = Path.Combine(Path.GetDirectoryName(zip)!, "examples");
if (Directory.Exists(folder)) Directory.Delete(folder, recursive: true);
ZipFile.ExtractToDirectory(zip, folder);

// Ironfly prints `FAIL  file: why` for each file that doesn't round-trip.
var start = new ProcessStartInfo("cargo", ["test", "--quiet", "--test", "corpus", "--", folder])
{
    WorkingDirectory = Path.GetDirectoryName(Check.Tests),
    RedirectStandardOutput = true,
};
using var cargo = Process.Start(start)!;
var log = cargo.StandardOutput.ReadToEnd();
cargo.WaitForExit();
// Without its summary, it didn't run, such as when it doesn't build.
if (!Regex.IsMatch(log, @"^\d+ passed, \d+ failed$", RegexOptions.Multiline))
{
    Console.WriteLine(log);
    return 1;
}
var ironfly = Regex.Matches(log, @"^FAIL  (.+?): (.*)$", RegexOptions.Multiline)
    .ToDictionary(m => m.Groups[1].Value, m => m.Groups[2].Value);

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
    var firely = Firely.RoundTrip(File.ReadAllBytes(Path.Combine(folder, file)));
    if (firely != "ok") found.Add(($"{file} Firely", firely));
    return found;
}
