#!/usr/bin/env dotnet
// Runs the HL7 validator on each .json file of a folder, and writes its OperationOutcomes to another, under the same names:
// `dotnet run poc/validator/hl7.cs -- <input folder> <output folder>`. Exits with 0 if it ran, whatever it found.
// `tests/run-validator.cs` runs it too, but keeps only the errors. Some rules of R4, such as dom-6, are warnings.

#:include ../../tests/check.cs
#:property PublishAot=false

using System.ComponentModel;
using System.Diagnostics;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;

if (args is not [var input, var output])
{
    Console.Error.WriteLine("usage: dotnet run poc/validator/hl7.cs -- <input folder> <output folder>");
    return 2;
}

// The same version as there, because both use the same file.
var pinned = Regex.Matches(File.ReadAllText(Path.Combine(Check.Tests, "run-validator.cs")), @"const string (Url|Sha256) = ""(.*)"";")
    .ToDictionary(match => match.Groups[1].Value, match => match.Groups[2].Value);
var folder = Path.GetFullPath(Path.Combine(Check.Tests, "../target/validator"));
var jar = Path.Combine(folder, "validator_cli.jar");
if (!File.Exists(jar) || Convert.ToHexStringLower(SHA256.HashData(File.ReadAllBytes(jar))) != pinned["Sha256"])
{
    Console.WriteLine($"Download {pinned["Url"]}\nto {jar}");
    return 1;
}
// Such as `target/validator/java/jdk-21.0.13.1+2-jre/bin/java.exe`, else the one on the PATH.
var java = Directory.CreateDirectory(Path.Combine(folder, "java")).GetDirectories()
    .Select(jdk => Path.Combine(jdk.FullName, "bin", OperatingSystem.IsWindows() ? "java.exe" : "java"))
    .FirstOrDefault(File.Exists) ?? "java";

// Beside the validator, which opens them one by one.
_ = Task.Run(OpenPackages);

// In parts of up to 40 MB, because large files fill the memory.
var files = Directory.GetFiles(input, "*.json").Order(StringComparer.Ordinal).ToList();
var size = 0L;
var parts = files.GroupBy(file => (size += new FileInfo(file).Length) / 40_000_000).Select(part => part.ToArray());
var outcomes = new Dictionary<string, string>();
foreach (var part in parts)
{
    if (part.Length < files.Count) Console.Error.WriteLine($"{outcomes.Count} of {files.Count} files validated");
    if (!Validate(part)) return 1;
}
Directory.CreateDirectory(output);
foreach (var (file, outcome) in outcomes) File.WriteAllText(Path.Combine(output, Path.GetFileName(file)), outcome);
return 0;

// Windows scans each file for viruses when it is first opened, and again some time later. That takes up to 0.1 s,
// and the validator needs thousands of these. Several at once take a fraction of the time.
static void OpenPackages()
{
    var packages = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".fhir", "packages");
    if (!OperatingSystem.IsWindows() || !Directory.Exists(packages)) return;
    Parallel.ForEach(Directory.EnumerateFiles(packages, "*.json", SearchOption.AllDirectories),
        new ParallelOptions { MaxDegreeOfParallelism = 32 }, file =>
        {
            // The validator may be writing it, on its first run.
            try { File.OpenRead(file).Dispose(); }
            catch (IOException) { }
        });
}

bool Validate(string[] part)
{
    // Numbered copies in a folder, to pass only that, as `tests/run-validator.cs` does.
    var copies = Directory.CreateTempSubdirectory("ironfly-").FullName;
    foreach (var (i, file) in part.Index()) File.Copy(file, Path.Combine(copies, $"{i}.json"));
    var written = Path.Combine(copies, "output.json");
    var log = "";
    // Even without a terminology server, each start asks packages2.fhir.org for the newest hl7.terminology, and waits minutes if that is slow.
    // So the network is only for a first run, which has no FHIR packages yet: without them, it fails before it gets to `...go!`.
    foreach (string[] network in new string[][] { ["-no-http-access"], [] })
    {
        // The options of `tests/run-validator.cs`, without a terminology server.
        var start = new ProcessStartInfo(java, ["-Xmx8g", "-jar", jar, ".",
            "-version", "4.0.1", "-output", written, "-tx", "n/a", "-disable-default-resource-fetcher", "-assumeValidRestReferences",
            "-allow-example-urls=true", "-extension", "http://example.org", "-txCache", "n/a", .. network])
            { WorkingDirectory = copies, RedirectStandardOutput = true };
        try
        {
            using var validator = Process.Start(start)!;
            log = validator.StandardOutput.ReadToEnd();
            validator.WaitForExit();
        }
        catch (Win32Exception e)
        {
            log = e.Message;
        }
        if (log.Contains("...go!")) break;
    }
    // Nothing is written if the validator itself fails.
    if (!File.Exists(written))
    {
        Directory.Delete(copies, recursive: true);
        Console.WriteLine($"{log}\nThe validator failed. It needs Java 17 or later: unpack one from https://adoptium.net into {Path.Combine(folder, "java")}");
        return false;
    }
    using var results = JsonDocument.Parse(File.ReadAllBytes(written));
    Directory.Delete(copies, recursive: true);
    // For a single file, the result is its outcome, not a Bundle.
    if (!results.RootElement.TryGetProperty("entry", out var entries))
    {
        outcomes[part[0]] = results.RootElement.GetRawText();
        return true;
    }
    foreach (var outcome in entries.EnumerateArray().Select(entry => entry.GetProperty("resource")))
    {
        var copy = outcome.GetProperty("extension").EnumerateArray()
            .First(e => e.GetProperty("url").GetString()!.EndsWith("/operationoutcome-file"))
            .EnumerateObject().First(p => p.Name.StartsWith("value")).Value.GetString();
        outcomes[part[int.Parse(Path.GetFileNameWithoutExtension(copy)!)]] = outcome.GetRawText();
    }
    return true;
}
