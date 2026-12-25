// What `tests/examples.cs` and `tests/hl7.cs` share: downloading a suite, and running Ironfly on a folder.

using System.Diagnostics;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;

static class Suite
{
    /// The path of the zip in `target`, downloaded the first time, or null if its hash is wrong.
    public static async Task<string?> Download(string url, string sha256, string name)
    {
        var zip = Path.GetFullPath(Path.Combine(Check.Tests, "../target", name));
        if (!File.Exists(zip))
        {
            Directory.CreateDirectory(Path.GetDirectoryName(zip)!);
            // hl7.org can take longer than the default 100 seconds.
            using var http = new HttpClient { Timeout = TimeSpan.FromMinutes(10) };
            // hl7.org refuses a request without one.
            http.DefaultRequestHeaders.UserAgent.ParseAdd("ironfly-tests");
            File.WriteAllBytes(zip, await http.GetByteArrayAsync(url));
        }
        using var stream = File.OpenRead(zip);
        if (Convert.ToHexStringLower(SHA256.HashData(stream)) == sha256) return zip;
        Console.WriteLine($"{zip} is not {url} as pinned. Delete it to download it again.");
        return null;
    }

    /// Why each file in `folder` that doesn't round-trip through Ironfly doesn't, or null if Ironfly didn't run.
    public static Dictionary<string, string>? Failures(string folder)
    {
        // Ironfly prints `FAIL  file: why` for each.
        var log = Ironfly(folder);
        if (Regex.IsMatch(log, @"^\d+ passed, \d+ failed$", RegexOptions.Multiline))
            return Regex.Matches(log, @"^FAIL  (.+?): (.*)$", RegexOptions.Multiline)
                .ToDictionary(m => m.Groups[1].Value, m => m.Groups[2].Value);
        // Without its summary, it didn't run, such as when it doesn't build.
        Console.WriteLine(log);
        return null;
    }

    public static string Ironfly(params string[] args) => Cargo("corpus", args);

    /// What `cargo test` prints for one test file, given `args`.
    public static string Cargo(string test, params string[] args)
    {
        var start = new ProcessStartInfo("cargo", ["test", "--quiet", "--release", "--test", test, "--", .. args])
        {
            WorkingDirectory = Path.GetDirectoryName(Check.Tests),
            RedirectStandardOutput = true,
            // Otherwise it reads `g/cm²` in the terminal's encoding.
            StandardOutputEncoding = Encoding.UTF8,
        };
        using var cargo = Process.Start(start)!;
        var log = cargo.StandardOutput.ReadToEnd();
        cargo.WaitForExit();
        return log;
    }
}
