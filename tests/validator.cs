#!/usr/bin/env dotnet
// Checks that the valid test files are valid FHIR, and that it finds each error of the files with several:
// `dotnet run tests/validator.cs`. Prints the HL7 validator's errors for each valid file, each error it misses,
// and UNSETTLED for one not settled below.
// Warnings are left out: they give advice, or need a terminology server.
// Java 17 or later runs it: the one whose path you pass, else one unpacked into target/validator/java,
// else the one on your PATH.

#:property PublishAot=false
#:include check.cs

using System.Diagnostics;
using System.ComponentModel;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;

const string Url = "https://github.com/hapifhir/org.hl7.fhir.core/releases/download/7.0.10/validator_cli.jar";
const string Sha256 = "ffbde7e60e6a949a0bc6f73461732f06f47fad96e2df13bd95094c83e5143e37";

// The validator reports an error, but the file belongs in our tests.
var settled = new HashSet<string>
{
    // Required elements are part of validation, not parsing: https://hl7.org/fhir/R4/validation.html
    "patient/missing-required.json Validation_VAL_Profile_Minimum",
    "observation/missing-required.json Validation_VAL_Profile_Minimum",
    // ele-1 counts an element with only an id as empty. We reject only `{}`: https://hl7.org/fhir/R4/element.html
    "patient/missing-required.json ele-1",
    "metadata/array-null-value.json ele-1",
    "metadata/extension-value.json ele-1",
    "metadata/oid-and-uuid.json ele-1",
    // Seconds may have fractions: https://hl7.org/fhir/R4/datatypes.html#time
    "primitive/time.json Type_Specific_Checks_DT_Time_Valid",
    // `urn:oid:1.2.3` and `urn:oid:0.1` match R4's pattern: https://hl7.org/fhir/R4/datatypes.html#oid
    "primitive/uri.json Type_Specific_Checks_DT_OID_Valid",
    "primitive/oid.json Type_Specific_Checks_DT_OID_Valid",
    "choice/extension-value-other.json Type_Specific_Checks_DT_OID_Valid",
    "metadata/oid-and-uuid.json Type_Specific_Checks_DT_OID_Valid",
    // EUR is a currency, but looking it up needs a terminology server: https://hl7.org/fhir/R4/valueset-currencies.html
    "choice/extension-value-other.json UNABLE_TO_INFER_CODESYSTEM_UNKNOWN_SYSTEM",
    "choice/extension-value-other.json Terminology_TX_NoValid_16",
    // `HTTP://` is absolute too: https://hl7.org/fhir/R4/extensibility.html#Extension
    "extension/url-text.json Extension_EXT_URL_Absolute",
    // HL7's examples use extensions with no definition in R4. It should exist, but needn't:
    // https://hl7.org/fhir/R4/extensibility.html#Extension
    "official/json-edge-cases.json Extension_EXT_Unknown_NotHere",
    "official/json-edge-cases.json Type_Specific_Checks_DT_URL_Resolve",
    "official/observation-example-genetics-brcapat.json Extension_EXT_Unknown_NotHere",
    "official/observation-example-genetics-brcapat.json Type_Specific_Checks_DT_URL_Resolve",
    // HL7's example has an OID without `urn:oid:`: https://hl7.org/fhir/R4/datatypes.html#Identifier
    "official/json-edge-cases.json TYPE_SPECIFIC_CHECKS_DT_IDENTIFIER_IETF_SYSTEM_VALUE",
    // HL7's example has no date, which a profile requires: https://hl7.org/fhir/R4/bodytemp.html
    "official/observation-example-f202-temperature.json Validation_VAL_Profile_Minimum",

    // Errors it misses in the files with several.
    // Resource is abstract, so nothing is a Resource itself: https://hl7.org/fhir/R4/resource.profile.json
    "invalid/unsupported-resources-in-contained.json UNSUPPORTED_RESOURCE Patient.contained[2]",
    // "String property values can never be empty", even with metadata: https://hl7.org/fhir/R4/json.html
    "invalid/value-and-metadata-errors.json INVALID_PRIMITIVE Patient.name[0].given[0]",
    // Each item is a string, so an array is an error at its item: https://hl7.org/fhir/R4/json.html#repeat.
    // It names the whole `given`.
    "invalid/array-in-array.json INVALID_TYPE Patient.name[1].given[0]",
    // "Markdown is a string, and subject to the same rules (e.g. length limit)": https://hl7.org/fhir/R4/datatypes.html#markdown
    "invalid/string-too-long.json INVALID_PRIMITIVE Observation.note[0].text",
};

var jar = Path.GetFullPath(Path.Combine(Check.Tests, "../target/validator/validator_cli.jar"));
if (!File.Exists(jar) || Convert.ToHexStringLower(SHA256.HashData(File.ReadAllBytes(jar))) != Sha256)
{
    Console.WriteLine($"Download {Url}\nto {jar}");
    return 1;
}

var javaFolder = Path.Combine(Path.GetDirectoryName(jar)!, "java");
var java = args.FirstOrDefault() ?? Unpacked(javaFolder) ?? "java";
var javaVersion = JavaVersion(java);
if (javaVersion < 17)
{
    var found = javaVersion == 0 ? "not found" : $"Java {javaVersion}";
    Console.WriteLine($"The validator needs Java 17 or later, but {java} is {found}.");
    Console.WriteLine($"Unpack one from https://adoptium.net into {javaFolder}, or pass its path.");
    return 1;
}

var cases = Check.Cases();
var expected = cases.Where(c => c.Expect == "ok").Select(c => c.File).ToList();
// It finds more errors than we do in these, because it also validates.
var several = cases.Where(c => c.Expect.Contains(", ")).ToList();

var output = Path.ChangeExtension(jar, ".json");
File.Delete(output);
var start = new ProcessStartInfo(java) { WorkingDirectory = Check.Corpus, RedirectStandardOutput = true };
string[] options = [
    "-version", "4.0.1", "-output", output,
    // Use no terminology server, and fetch nothing the files refer to.
    "-tx", "n/a", "-disable-default-resource-fetcher",
    // Our files use made-up URLs.
    "-allow-example-urls=true", "-extension", "http://example.org",
];
var arguments = new[] { "-jar", jar }.Concat(expected).Concat(several.Select(c => c.File)).Concat(options);
foreach (var arg in arguments) start.ArgumentList.Add(arg);
using var validator = Process.Start(start)!;
var log = validator.StandardOutput.ReadToEnd();
validator.WaitForExit();

// Nothing is written if the validator itself fails.
if (!File.Exists(output))
{
    Console.WriteLine(log);
    return 1;
}
using var results = JsonDocument.Parse(File.ReadAllBytes(output));
var errors = results.RootElement.GetProperty("entry").EnumerateArray()
    .Select(entry => entry.GetProperty("resource"))
    .ToDictionary(
        outcome => Extension(outcome, "operationoutcome-file").Replace('\\', '/'),
        outcome => outcome.GetProperty("issue").EnumerateArray()
            .Where(issue => issue.GetProperty("severity").GetString() is "error" or "fatal")
            .ToList());

var files = expected.Select(file => (file, Findings(file)))
    .Concat(several.Select(c => (c.File, Missed(c.File, c.Expect))))
    .ToList();
return Check.Report(files, settled);

List<(string Key, string Text)> Findings(string file) =>
    errors.TryGetValue(file, out var found)
        ? [.. found.Select(issue => ($"{file} {MessageId(issue)}", Text(issue)))]
        : [(file, "not validated")];

// Each of our errors, such as `UNKNOWN_ELEMENT Patient.colour`, that the validator doesn't report.
List<(string Key, string Text)> Missed(string file, string expect) =>
    errors.TryGetValue(file, out var found)
        ? [.. expect.Split(", ")
            .Where(error => !found.Any(issue => Reports(issue, error.Split(' ')[1])))
            .Select(error => ($"{file} {error}", "not reported by the validator"))]
        : [(file, "not validated")];

// Rules about ids, references and Bundles are validation, so their errors don't count.
// At the path, or for an unrecognized property, at its parent: `Patient` with "Unrecognized property 'colour'".
// Its paths have comments, such as `Bundle.entry[0].resource/*Patient/null*/.birthDate`,
// and name a choice's type: `Observation.value.ofType(string)` is our `Observation.value[x]`.
static bool Reports(JsonElement issue, string path)
{
    string[] validation = ["Resource_RES_ID_Missing", "CONTAINED_ORPHAN_DOM3", "bdl-5", "BUNDLE_BUNDLE_ENTRY_FULLURL_REQUIRED"];
    if (validation.Contains(MessageId(issue)) || !issue.TryGetProperty("expression", out var expression)) return false;
    var at = Regex.Replace(expression[0].GetString()!, @"/\*.*?\*/", "");
    at = Regex.Replace(at, @"\.ofType\(\w+\)", "[x]");
    var dot = path.LastIndexOf('.');
    var name = path[(dot + 1)..].Replace("[x]", "");
    return at == path || (dot > 0 && at == path[..dot] && Text(issue).Contains($"'{name}"));
}

// Such as `target/validator/java/jdk-21.0.13.1+2-jre/bin/java.exe`.
static string? Unpacked(string folder) =>
    Directory.Exists(folder)
        ? Directory.GetDirectories(folder)
            .Select(jdk => Path.Combine(jdk, "bin", OperatingSystem.IsWindows() ? "java.exe" : "java"))
            .FirstOrDefault(File.Exists)
        : null;

// `java -version` prints `openjdk version "21.0.13"`, or `java version "1.8.0_513"` for Java 8.
// Returns 0 if Java can't be run.
static int JavaVersion(string java)
{
    try
    {
        using var process = Process.Start(new ProcessStartInfo(java, "-version") { RedirectStandardError = true })!;
        var text = process.StandardError.ReadToEnd();
        process.WaitForExit();
        var match = Regex.Match(text, @"version ""(?:1\.)?(\d+)");
        return match.Success ? int.Parse(match.Groups[1].Value) : 0;
    }
    catch (Win32Exception)
    {
        return 0;
    }
}

// Such as `ele-1`, from `http://hl7.org/fhir/StructureDefinition/Element#ele-1`.
static string MessageId(JsonElement issue) =>
    Extension(issue, "operationoutcome-message-id").Split('#')[^1];

static string Text(JsonElement issue) => issue.GetProperty("details").GetProperty("text").GetString()!;

// Empty if there is none: an error in the JSON has no message id.
static string Extension(JsonElement element, string name) =>
    element.GetProperty("extension").EnumerateArray()
        .Where(e => e.GetProperty("url").GetString()!.EndsWith('/' + name))
        .Select(e => e.EnumerateObject().First(p => p.Name.StartsWith("value")).Value.GetString()!)
        .FirstOrDefault("");
