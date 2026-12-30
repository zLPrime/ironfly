#!/usr/bin/env dotnet
// Checks the services of the website: `dotnet run poc/web/tests/services.cs`. It needs Docker, and builds their images.
// Each must answer as its command line does, on our cases and on Microsoft's tests, and leave no input behind:
// it runs on a read-only disk, and its log must not grow, whatever is sent.
// Prints UNSETTLED for an answer that differs, unless it is settled below.

#:include ../../../tests/check.cs
#:include ../../../tests/suite.cs
#:property PublishAot=false

using System.Diagnostics;
using System.IO.Compression;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using static Command;

var settled = new HashSet<string>();

var root = Path.GetDirectoryName(Check.Tests)!;
var web = Path.Combine(root, "poc/web");
var texts = await MicrosoftTool.Download();
if (texts is null) return 1;
// The images must have the versions that the other checks pin.
foreach (var (service, file) in new[] { ("hl7", "tests/run-validator.cs"), ("microsoft", "poc/anonymizer/tests/compare.cs") })
{
    var hash = Regex.Match(File.ReadAllText(Path.Combine(web, service, "Dockerfile")), @"sha256:(\w+) https://github.com").Groups[1].Value;
    if (File.ReadAllText(Path.Combine(root, file)).Contains($"\"{hash}\"")) continue;
    Console.WriteLine($"poc/web/{service}/Dockerfile has another version than {file}");
    return 1;
}
await Task.WhenAll(Docker("build", "-t", "ironfly-hl7", Path.Combine(web, "hl7")),
    Docker("build", "-t", "ironfly-microsoft", Path.Combine(web, "microsoft")));

// The options of `hl7.cs` that count for each file, as the server takes them.
const string Address = "validateResource?assumeValidRestReferences=true&allowExampleUrls=true&extension=http://example.org";
// It only listens inside its container, so that needs an option, in the middle of the image's own command.
var command = JsonNode.Parse(await Docker("inspect", "--format", "{{json .Config.Entrypoint}}", "ironfly-hl7"))!.Deserialize<string[]>()!;
const string Server = "server 3000";
if (command is not ["sh", "-c", var line] || !line.Contains(Server))
{
    Console.WriteLine($"poc/web/hl7/Dockerfile doesn't start `{Server}` with `sh -c`");
    return 1;
}
// The memory is that of `compose.yml`.
await using var hl7 = await Service.Start("ironfly-hl7", 3000, "2g", "sh", "-c", line.Replace(Server, $"{Server} -allowNetworkAccess"));
await using var microsoft = await Service.Start("ironfly-microsoft", 8080, "1g");

var findings = new List<(string File, List<(string Key, string Text)> Found)>();
var resources = File.ReadLines(Path.Combine(root, "poc/validator/tests/cases.txt"))
    .Where(line => line != "" && !line.StartsWith('#'))
    .Select(line => line[(line.IndexOf('|') + 1)..].Trim())
    .Select(text => (Name: text, Json: Resource(text))).ToList();
var expected = CompareHl7();
await CompareMicrosoft();
await expected;
await Break(hl7, Address, resources[0].Json);
await Break(microsoft, "anonymize", JsonSerializer.Serialize(new { rules = "{}", input = resources[0].Json }));
foreach (var service in new[] { hl7, microsoft })
    findings.Add((service.Image, await service.Log() is var log && log == service.FirstLog ? [] : [($"{service.Image} log", log)]));
var exitCode = Check.Report(findings, settled, "checks");
Console.WriteLine($"Memory at most: {await hl7.Memory()} for HL7, {await microsoft.Memory()} for Microsoft");
return exitCode;

// Our cases, checked by the HL7 validator in the same image. It takes a folder at once, as it loads for 15 s.
// But then a file can get other advice than alone, so one that differs is checked again alone.
async Task CompareHl7()
{
    var together = await CommandLine(resources);
    foreach (var resource in resources)
    {
        var got = Issues(await hl7.Post(Address, resource.Json));
        var alone = got == Issues(together[resource.Name]) ? got : Issues((await CommandLine([resource]))[resource.Name]);
        lock (findings) findings.Add((resource.Name, got == alone ? [] : [(resource.Name, Difference(alone, got))]));
    }
}

async Task<Dictionary<string, string>> CommandLine(List<(string Name, string Json)> resources)
{
    // As `hl7.cs` passes them, from `-tx` on.
    var options = Regex.Match(File.ReadAllText(Path.Combine(root, "poc/validator/hl7.cs")), @"""-tx"",[^]]*").Value;
    var id = (await Docker(["create", "--entrypoint", "java", "ironfly-hl7", "-jar", "validator_cli.jar", "/tmp/in", "-version", "4.0.1",
        "-output", "/tmp/out.json", .. Regex.Matches(options, @"""([^""]+)""").Select(match => match.Groups[1].Value), "-no-http-access"])).Trim();
    var folder = Directory.CreateTempSubdirectory("ironfly-").FullName;
    try
    {
        var input = Directory.CreateDirectory(Path.Combine(folder, "in")).FullName;
        foreach (var (i, resource) in resources.Index()) File.WriteAllText(Path.Combine(input, $"{i}.json"), resource.Json);
        await Docker("cp", input, $"{id}:/tmp/in");
        await Docker("start", "--attach", id);
        await Docker("cp", $"{id}:/tmp/out.json", folder);
        var output = JsonNode.Parse(File.ReadAllText(Path.Combine(folder, "out.json")))!;
        // For a single file, the result is its outcome, not a Bundle.
        if (output["entry"] is not JsonArray entries) return new() { [resources[0].Name] = output.ToJsonString() };
        return entries.Select(entry => entry!["resource"]!).ToDictionary(outcome => resources[int.Parse(Path.GetFileNameWithoutExtension(
            outcome["extension"]!.AsArray().First(e => $"{e!["url"]}".EndsWith("/operationoutcome-file"))!["valueString"]!.GetValue<string>()))].Name,
            outcome => outcome.ToJsonString());
    }
    finally
    {
        Directory.Delete(folder, recursive: true);
        await Docker("rm", "--force", id);
    }
}

// Our cases and Microsoft's tests, each in a run of its own, as an error stops the others.
async Task CompareMicrosoft()
{
    var command = File.ReadLines(Path.Combine(root, "poc/anonymizer/tools.txt")).First(line => line.StartsWith("microsoft"))
        .Split('|')[1].Split(' ', StringSplitOptions.RemoveEmptyEntries);
    var tests = MicrosoftTool.Tests
        .Select(test => (Name: $"{test.Rules} {test.Input}", Rules: MicrosoftTool.Rules(texts, test.Rules), Input: texts[$"TestResources/{test.Input}.json"]))
        .Concat(AnonymizerCases());
    var folder = Directory.CreateTempSubdirectory("ironfly-").FullName;
    await Parallel.ForEachAsync(tests.Index(), new ParallelOptions { MaxDegreeOfParallelism = 6 }, async (numbered, _) =>
    {
        var (i, test) = numbered;
        var (input, output, rules) = (Path.Combine(folder, $"{i}/in"), Path.Combine(folder, $"{i}/out"), Path.Combine(folder, $"{i}/rules.json"));
        Directory.CreateDirectory(input);
        File.WriteAllText(Path.Combine(input, "input.json"), test.Input);
        File.WriteAllText(rules, test.Rules);
        var log = await Run(command[0], command[1..].Select(word => word.Replace("{input}", input).Replace("{output}", output).Replace("{rules}", rules)));
        var result = Path.Combine(output, "input.json");
        var expected = File.Exists(result) ? File.ReadAllText(result) : "error: " + Messages(log);
        var got = await microsoft.Post("anonymize", JsonSerializer.Serialize(new { rules = test.Rules, input = test.Input }));
        // On Windows, its lines end in \r\n, also where it puts JSON into a string.
        (expected, got) = (Lines(expected), Lines(got));
        lock (findings) findings.Add((test.Name, got == expected ? [] : [(test.Name, Difference(expected, got))]));
    });
    Directory.Delete(folder, recursive: true);
}

// The rules and input of each result in `cases.txt`, read as in `poc/anonymizer/tests/rules.rs`.
IEnumerable<(string Name, string Rules, string Input)> AnonymizerCases()
{
    var (rules, input) = ("", "");
    foreach (var (i, line) in File.ReadLines(Path.Combine(root, "poc/anonymizer/tests/cases.txt")).Index())
    {
        if (line == "" || line.StartsWith('#')) continue;
        var (kind, value) = (line[..line.IndexOf(' ')], line[line.IndexOf(' ')..].Trim());
        if (kind == "rules")
        {
            var list = value.Split("; ").Select(rule => rule.Split(' ', 3)).Select(words =>
                $$"""{"path":"{{words[0]}}","method":"{{words[1]}}"{{(words.Length == 3 ? $",\"{(words[1] == "substitute" ? "replaceWith" : "cases")}\":{words[2]}" : "")}}}""");
            rules = $$$"""{"fhirPathRules":[{{{string.Join(',', list)}}}],"parameters":{"dateShiftKey":"123","cryptoHashKey":"123"}}""";
            input = Resource("Patient");
        }
        else if (kind == "with") rules = rules.Replace("\"parameters\":{", $"\"parameters\":{{{value},");
        else if (kind == "json") rules = value;
        else if (kind == "in") input = Resource(value);
        else yield return ($"line {i + 1}", rules, input);
    }
}

// What isn't a resource, and requests that are broken off: in the middle, and before the answer. Then the service must answer as before.
async Task Break(Service service, string path, string body)
{
    var before = await service.Post(path, body);
    foreach (var broken in new[] { "", "Chalmers", body[..^9], body.Replace("Patient", "Chalmers") }) await service.Post(path, broken);
    foreach (var length in new[] { body.Length / 2, body.Length }) await service.BreakOff(path, body, length);
    var after = await service.Post(path, body);
    findings.Add(($"{service.Image} after errors", after == before ? [] : [($"{service.Image} after errors", Difference(before, after))]));
}

// `Patient "active":true` as JSON.
static string Resource(string text) =>
    text.Split(' ', 2) is [var type, var fields] ? $$"""{"resourceType":"{{type}}",{{fields}}}""" : $$"""{"resourceType":"{{text}}"}""";

// The issues of an outcome. The rest is a text made of them, and the name of the file.
static string Issues(string outcome) => JsonNode.Parse(outcome)!["issue"]!.ToJsonString();

// The messages of the first error in Microsoft's log, without its type and where it was.
static string Messages(string log)
{
    var error = log.Split("ErrorMessage: ")[1];
    var lines = error.Split('\n').Where(line => !Regex.IsMatch(line, @"^   (at |--- End)|^\s*$"));
    return string.Join('\n', lines.Select(line => Regex.Replace(line.TrimEnd(), @"^( ---> )?[\w.]+Exception: ", "")));
}

static string Lines(string text) => Regex.Replace(text.Replace(@"\r\n", @"\n"), @"\s*\n", "\n").Trim();

// The first place where they differ, and what follows.
static string Difference(string expected, string got)
{
    var start = expected.Zip(got).TakeWhile(pair => pair.First == pair.Second).Count();
    return $"{Short(got)} instead of {Short(expected)}";
    string Short(string text) => text[Math.Max(0, start - 40)..Math.Min(text.Length, start + 60)].Replace('\n', ' ');
}

/// Microsoft's tool and its own tests, as in `poc/anonymizer/tests/compare.cs`.
static class MicrosoftTool
{
    const string Repository = "https://github.com/microsoft/Tools-for-Health-Data-Anonymization";

    /// The rules and input of each test, from the table in `compare.cs`.
    public static readonly (string Rules, string Input)[] Tests =
        Regex.Matches(File.ReadAllText(Path.Combine(Check.Tests, "../poc/anonymizer/tests/compare.cs")), @"^    \(""(\S+)"", ""(\S+)"", ", RegexOptions.Multiline)
            .Select(match => (match.Groups[1].Value, match.Groups[2].Value)).ToArray();

    /// Downloads both the first time. Returns the text of each file of the tests, such as `TestResources/patient-basic.json`,
    /// or null if a hash is wrong.
    public static async Task<Dictionary<string, string>?> Download()
    {
        var release = await Suite.Download($"{Repository}/releases/download/v4.2.2/Microsoft.Health.Fhir.Anonymizer.R4.CommandLineTool.zip",
            "ee30fb393246f2257f5244d0c510d5b0cfc7004c14505bf4df59cefbb21ea76a", "anonymizer/microsoft.zip");
        var source = await Suite.Download($"{Repository}/archive/ebb8f3017c99e9895c2fea66037c45c4b879ba27.zip",
            "f2d455b4e60fbf155f76ddc308553a29834078201f1139616c4556e9c2f8fa56", "anonymizer/tests.zip");
        if (release is null || source is null) return null;
        ZipFile.ExtractToDirectory(release, Path.Combine(Path.GetDirectoryName(release)!, "microsoft"), overwriteFiles: true);
        using var archive = ZipFile.OpenRead(source);
        return archive.Entries.Where(e => e.Name.EndsWith(".json") && e.FullName.Contains("FunctionalTests/"))
            .ToDictionary(e => e.FullName[(e.FullName.IndexOf("FunctionalTests/") + "FunctionalTests/".Length)..], Text);
    }

    /// The rules of a test, such as `common-config`.
    public static string Rules(Dictionary<string, string> texts, string name) =>
        texts.GetValueOrDefault($"Configurations/{name}.json") ?? texts[$"{name}.json"];

    // Without the byte order mark that some start with, which JSON must not have.
    static string Text(ZipArchiveEntry entry)
    {
        using var reader = new StreamReader(entry.Open());
        return reader.ReadToEnd();
    }
}

/// A service in a container that can't write to its disk, on a free port of this computer.
sealed class Service(string image, string id, int port, string firstLog) : IAsyncDisposable
{
    static readonly HttpClient Http = new();

    public string Image => image;
    public string FirstLog => firstLog;

    /// Runs the image's own command, unless another is given.
    public static async Task<Service> Start(string image, int port, string memory, params string[] command)
    {
        string[] program = command is [var first, ..] ? ["--entrypoint", first] : [];
        var id = (await Docker(["run", "--detach", "--read-only", "--memory", memory, "--publish", $"127.0.0.1::{port}",
            .. program, image, .. command.Skip(1)])).Trim();
        var published = int.Parse((await Docker("port", id, $"{port}")).Trim().Split(':')[^1]);
        // It is ready once it answers anything. HL7's loads its packages first.
        for (var clock = Stopwatch.StartNew(); clock.Elapsed < TimeSpan.FromMinutes(3); await Task.Delay(200))
            try
            {
                await Http.GetAsync($"http://127.0.0.1:{published}/");
                return new(image, id, published, await Docker("logs", id));
            }
            catch (HttpRequestException) { }
        throw new Exception($"{image} doesn't start: {await Docker("logs", id)}");
    }

    /// The answer, such as `error: Invalid FHIR path`.
    public async Task<string> Post(string path, string body)
    {
        using var answer = await Http.PostAsync($"http://127.0.0.1:{port}/{path}", new StringContent(body, Encoding.UTF8, "application/json"));
        return (answer.IsSuccessStatusCode ? "" : "error: ") + await answer.Content.ReadAsStringAsync();
    }

    /// Sends the first `length` bytes of a body, and goes away.
    public async Task BreakOff(string path, string body, int length)
    {
        using var client = new TcpClient("127.0.0.1", port);
        var bytes = Encoding.UTF8.GetBytes(body);
        var head = $"POST /{path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {bytes.Length}\r\n\r\n";
        await client.GetStream().WriteAsync(Encoding.UTF8.GetBytes(head).Concat(bytes[..Math.Min(length, bytes.Length)]).ToArray());
    }

    public Task<string> Log() => Docker("logs", id);

    /// Such as `612 MB`, the most that the container ever used.
    public async Task<string> Memory() => $"{long.Parse(await Docker("exec", id, "cat", "/sys/fs/cgroup/memory.peak")) / 1_000_000} MB";

    public async ValueTask DisposeAsync() => await Docker("rm", "--force", id);
}

static class Command
{
    /// What Docker prints. An error if it fails.
    public static Task<string> Docker(params string[] args) => Run("docker", args);

    public static async Task<string> Run(string program, IEnumerable<string> args)
    {
        using var process = Process.Start(new ProcessStartInfo(program, args)
            { WorkingDirectory = Path.GetDirectoryName(Check.Tests), RedirectStandardOutput = true, RedirectStandardError = true })!;
        var output = process.StandardOutput.ReadToEndAsync();
        var error = process.StandardError.ReadToEndAsync();
        await process.WaitForExitAsync();
        if (program == "docker" && process.ExitCode != 0) throw new Exception($"docker {string.Join(' ', args)}: {await error}");
        return await output + await error;
    }
}
