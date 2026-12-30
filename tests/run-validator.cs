// What `tests/validator.cs`, `tests/synthea.cs`, `tests/mutations.cs`, `tests/terminology.cs` and
// `poc/validator/tests/compare.cs` share: running the HL7 validator.
// Java 17 or later runs it: the one whose path you pass, else one unpacked into target/validator/java,
// else the one on your PATH.

using System.ComponentModel;
using System.Diagnostics;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;

/// An error, such as `ele-1` at `Patient.name[0]`. An error in the JSON has no id, and may have no place.
record Issue(string Id, string At, string Text);

static class Validator
{
    // The id of an error about a missing required element.
    const string Minimum = "Validation_VAL_Profile_Minimum";

    /// The ids it gives each error of `validate`.
    static readonly Dictionary<string, string[]> Ids = new()
    {
        ["MISSING_ELEMENT"] = [Minimum],
        ["INVALID_REFERENCE"] = ["Reference_REF_WrongTarget", "Reference_REF_BadTargetType", "Reference_REF_BadTargetType2"],
        // The last two are only its reason why a code isn't in the value set.
        ["INVALID_CODE"] = ["Terminology_TX_NoValid_16", "Terminology_TX_NoValid_1_CC", "Terminology_TX_Code_ValueSet",
            "UNABLE_TO_INFER_CODESYSTEM", "Unknown_Code_in_Version"],
    };

    /// Whether `issue` is about something `validate` checks. Not if a profile asks for the element, such as
    /// `StructureDefinition/bodytemp`: we only check R4's types, such as `Observation`.
    public static bool IsOurs(Issue issue) =>
        Ids.Values.Any(ids => ids.Contains(issue.Id))
        && (issue.Id != Minimum || Regex.IsMatch(issue.Text, "from http://hl7.org/fhir/StructureDefinition/[A-Z]"));

    /// Whether `issue` is our `error` of `validate`, such as `MISSING_ELEMENT Observation.code`.
    public static bool Reports(Issue issue, string error) =>
        error.Split(' ') is [var category, var path] && Ids[category].Contains(issue.Id)
        && Check.IsAt(path, issue.At.Replace(".coding[0].code", ""), issue.Text);

    const string Url = "https://github.com/hapifhir/org.hl7.fhir.core/releases/download/7.0.10/validator_cli.jar";
    const string Sha256 = "ffbde7e60e6a949a0bc6f73461732f06f47fad96e2df13bd95094c83e5143e37";

    /// The errors in each of the files, or null if the validator can't run. Says why, and how far it is.
    /// With a terminology `server`, also its warnings that the server doesn't know a code system, as `UNKNOWN_CODESYSTEM`.
    public static Dictionary<string, List<Issue>>? Run(string folder, List<string> files, string? java, string? server = null) =>
        Run(folder, files, java, server, outcome => Errors(outcome, server));

    /// What `convert` makes of the OperationOutcome of each file, which also has the warnings.
    public static Dictionary<string, T>? Run<T>(string folder, List<string> files, string? java, string? server, Func<JsonElement, T> convert)
    {
        var jar = Path.GetFullPath(Path.Combine(Check.Tests, "../target/validator/validator_cli.jar"));
        if (!File.Exists(jar) || Convert.ToHexStringLower(SHA256.HashData(File.ReadAllBytes(jar))) != Sha256)
        {
            Console.WriteLine($"Download {Url}\nto {jar}");
            return null;
        }

        var javaFolder = Path.Combine(Path.GetDirectoryName(jar)!, "java");
        java ??= Unpacked(javaFolder) ?? "java";
        var javaVersion = JavaVersion(java);
        if (javaVersion < 17)
        {
            var found = javaVersion == 0 ? "not found" : $"Java {javaVersion}";
            Console.WriteLine($"The validator needs Java 17 or later, but {java} is {found}.");
            Console.WriteLine($"Unpack one from https://adoptium.net into {javaFolder}, or pass its path.");
            return null;
        }

        // In parts of up to 40 MB, because large files fill the memory.
        var read = new Dictionary<string, T>();
        var size = 0L;
        var parts = files.GroupBy(file => (size += new FileInfo(Path.Combine(folder, file)).Length) / 40_000_000);
        foreach (var part in parts.Select(part => part.ToArray()))
        {
            if (part.Length < files.Count) Console.Error.WriteLine($"{read.Count} of {files.Count} files validated");
            if (!Validate(java, jar, folder, part, read, server, convert)) return null;
        }
        return read;
    }

    // Windows scans each file for viruses when it is opened, which is faster for several at once. The validator opens thousands, one by one.
    static readonly ParallelOptions AtOnce = new() { MaxDegreeOfParallelism = 32 };
    static Task? opening;

    // Opens the packages that the validator loaded the last time, such as `hl7.fhir.r4.core#4.0.1`. Not all there are:
    // after about 28,000 files, Windows can forget the first ones before the validator reads them.
    static void OpenPackages(string loaded)
    {
        if (!OperatingSystem.IsWindows() || !File.Exists(loaded)) return;
        var packages = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".fhir", "packages");
        foreach (var folder in File.ReadAllText(loaded).Split(", ").Select(name => Path.Combine(packages, name)).Where(Directory.Exists))
            Parallel.ForEach(Directory.EnumerateFiles(folder, "*.json", SearchOption.AllDirectories), AtOnce, file =>
            {
                // The validator may be writing it.
                try { File.OpenRead(file).Dispose(); }
                catch (IOException) { }
            });
    }

    /// Copies the files to `folder`, as `0.json`, `1.json` and so on, and opens each.
    static void Copy(string[] files, string folder) =>
        Parallel.For(0, files.Length, AtOnce, i =>
        {
            var copy = Path.Combine(folder, $"{i}.json");
            File.Copy(files[i], copy);
            File.OpenRead(copy).Dispose();
        });

    /// Runs the validator on the files in `folder`, and returns its log. It writes what it finds to `output`, or nothing if it fails.
    static string Start(string java, string jar, string folder, string output, string? server)
    {
        string[] options = [
            "-version", "4.0.1", "-output", output,
            // Without a server, it uses none. It fetches nothing the files refer to.
            "-tx", server ?? "n/a", "-disable-default-resource-fetcher",
            // Read the type in `Patient/1`, as we do.
            "-assumeValidRestReferences",
            // Our files use made-up URLs.
            "-allow-example-urls=true", "-extension", "http://example.org",
            // It keeps the server's answers there. Without a server, it would still use those of other runs.
            "-txCache", server is null ? "n/a" : Path.GetFullPath(Path.Combine(Check.Tests, "../target/terminology/validator")),
        ];
        var loaded = Path.Combine(Path.GetDirectoryName(jar)!, "packages.txt");
        opening ??= Task.Run(() => OpenPackages(loaded));
        // Offline, as it otherwise waits for packages2.fhir.org at each start. Without its FHIR packages, it doesn't get to `...go!`, and has to fetch them.
        // A server needs the network anyway.
        string[][] networks = server is null ? [["-no-http-access"], []] : [[]];
        var log = "";
        foreach (var network in networks)
        {
            var start = new ProcessStartInfo(java, ["-Xmx8g", "-jar", jar, ".", .. options, .. network])
                { WorkingDirectory = folder, RedirectStandardOutput = true };
            using var validator = Process.Start(start)!;
            log = validator.StandardOutput.ReadToEnd();
            validator.WaitForExit();
            if (log.Contains("...go!")) break;
        }
        // Another suite may be writing it.
        try { if (Regex.Match(log, @"Package Summary: \[(.+)\]") is { Success: true } summary) File.WriteAllText(loaded, summary.Groups[1].Value); }
        catch (IOException) { }
        return log;
    }

    static bool Validate<T>(string java, string jar, string folder, string[] files, Dictionary<string, T> read, string? server, Func<JsonElement, T> convert)
    {
        // Numbered copies in a folder, to pass only that: a command can't hold thousands of names, and each start loads for about 10 s.
        var copies = Directory.CreateTempSubdirectory("ironfly-").FullName;
        Copy([.. files.Select(file => Path.Combine(folder, file))], copies);
        var output = Path.Combine(copies, "output.json");
        var log = Start(java, jar, copies, output, server);

        // Nothing is written if the validator itself fails.
        if (!File.Exists(output))
        {
            Console.WriteLine(log);
            return false;
        }
        using var results = JsonDocument.Parse(File.ReadAllBytes(output));
        Directory.Delete(copies, recursive: true);
        // For a single file, the result is its outcome, not a Bundle.
        var outcomes = results.RootElement.TryGetProperty("entry", out var entries)
            ? entries.EnumerateArray().Select(entry => entry.GetProperty("resource"))
            : [results.RootElement];
        foreach (var outcome in outcomes)
        {
            var number = files.Length == 1 ? "0" : Path.GetFileNameWithoutExtension(Extension(outcome, "operationoutcome-file"));
            read[files[int.Parse(number)]] = convert(outcome);
        }
        return true;
    }

    static List<Issue> Errors(JsonElement outcome, string? server) =>
        [.. outcome.GetProperty("issue").EnumerateArray()
            .Where(issue => issue.GetProperty("severity").GetString() is "error" or "fatal"
                || server is not null && IsUnknownSystem(issue))
            // Such as `ele-1`, from `http://hl7.org/fhir/StructureDefinition/Element#ele-1`.
            .Select(issue => new Issue(
                server is not null && IsUnknownSystem(issue) ? "UNKNOWN_CODESYSTEM" : Extension(issue, "operationoutcome-message-id").Split('#')[^1],
                issue.TryGetProperty("expression", out var at) ? at[0].GetString()! : "",
                issue.GetProperty("details").GetProperty("text").GetString()!))];

    // Only the first about each code system has an id.
    static bool IsUnknownSystem(JsonElement issue) =>
        issue.GetProperty("details").GetProperty("text").GetString()!.StartsWith("A definition for CodeSystem '");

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

    // Empty if there is none.
    static string Extension(JsonElement element, string name) =>
        !element.TryGetProperty("extension", out var extensions) ? "" : extensions.EnumerateArray()
            .Where(e => e.GetProperty("url").GetString()!.EndsWith('/' + name))
            .Select(e => e.EnumerateObject().First(p => p.Name.StartsWith("value")).Value.GetString()!)
            .FirstOrDefault("");
}
