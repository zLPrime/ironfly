// Checks that the valid test files are valid FHIR: `dotnet run tests/validator.cs`.
// Prints the HL7 validator's errors for each file, and DIFF for one not settled below.
// Warnings are left out: they give advice, or need a terminology server.

#:property PublishAot=false

using System.Diagnostics;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text.Json;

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
    "metadata/raw-primitive.json ele-1",
    // Seconds may have fractions: https://hl7.org/fhir/R4/datatypes.html#time
    "primitive/time.json Type_Specific_Checks_DT_Time_Valid",
    // `urn:oid:1.2.3` matches R4's pattern: https://hl7.org/fhir/R4/datatypes.html#oid
    "primitive/uri.json Type_Specific_Checks_DT_OID_Valid",
    "choice/extension-value-raw.json Type_Specific_Checks_DT_OID_Valid",
    "metadata/raw-primitive.json Type_Specific_Checks_DT_OID_Valid",
    // EUR is a currency, but looking it up needs a terminology server: https://hl7.org/fhir/R4/valueset-currencies.html
    "choice/extension-value-raw.json UNABLE_TO_INFER_CODESYSTEM_UNKNOWN_SYSTEM",
    "choice/extension-value-raw.json Terminology_TX_NoValid_16",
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
};

var tests = Path.GetDirectoryName(ThisFile())!;
var corpus = Path.Combine(tests, "corpus");
var jar = Path.GetFullPath(Path.Combine(tests, "../target/validator/validator_cli.jar"));
if (!File.Exists(jar) || Convert.ToHexStringLower(SHA256.HashData(File.ReadAllBytes(jar))) != Sha256)
{
    Console.WriteLine($"Download {Url}\nto {jar}");
    return 1;
}

var expected = File.ReadLines(Path.Combine(corpus, "cases.txt"))
    .Where(line => line != "" && !line.StartsWith('#'))
    .Select(line => line.Split('|', StringSplitOptions.TrimEntries))
    .Where(fields => fields[1] == "ok")
    .Select(fields => fields[0])
    .ToList();

var output = Path.ChangeExtension(jar, ".json");
File.Delete(output);
var java = new ProcessStartInfo(args.FirstOrDefault("java")) { WorkingDirectory = corpus, RedirectStandardOutput = true };
string[] options = [
    "-version", "4.0.1", "-output", output,
    // Use no terminology server, and fetch nothing the files refer to.
    "-tx", "n/a", "-disable-default-resource-fetcher",
    // Our files use made-up URLs.
    "-allow-example-urls=true", "-extension", "http://example.org",
];
foreach (var arg in new[] { "-jar", jar }.Concat(expected).Concat(options)) java.ArgumentList.Add(arg);
using var validator = Process.Start(java)!;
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

var diffs = 0;
var unused = new HashSet<string>(settled);
foreach (var file in expected)
{
    if (!errors.TryGetValue(file, out var found))
    {
        diffs++;
        Console.WriteLine($"DIFF  {file}: not validated");
        continue;
    }
    if (found.Count == 0) Console.WriteLine($"ok    {file}");
    foreach (var issue in found)
    {
        // Such as `http://hl7.org/fhir/StructureDefinition/Element#ele-1`.
        var id = Extension(issue, "operationoutcome-message-id").Split('#')[^1];
        var known = settled.Contains($"{file} {id}");
        unused.Remove($"{file} {id}");
        if (!known) diffs++;
        Console.WriteLine($"{(known ? "ok  " : "DIFF")}  {file} {id}: {issue.GetProperty("details").GetProperty("text")}");
    }
}
foreach (var entry in unused)
{
    diffs++;
    Console.WriteLine($"DIFF  {entry}: settled, but not reported");
}

Console.WriteLine($"\n{expected.Count} files, {settled.Count} settled, {diffs} to settle");
return diffs > 0 ? 1 : 0;

static string Extension(JsonElement element, string name) =>
    element.GetProperty("extension").EnumerateArray()
        .First(e => e.GetProperty("url").GetString()!.EndsWith('/' + name))
        .EnumerateObject().First(p => p.Name.StartsWith("value")).Value.GetString()!;

static string ThisFile([CallerFilePath] string path = "") => path;
