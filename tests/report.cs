#!/usr/bin/env dotnet
// Runs every suite and prints a line for each: `dotnet run tests/report.cs`. Fails if any does. It takes about 20 minutes.
// `target/report` keeps what each printed. Those that take an hour, or need the network, are left out.
// Given the path of a Java after `--`, the validator uses that one.

#:include check.cs
#:property PublishAot=false

using System.Diagnostics;
using System.Text.RegularExpressions;

// One at a time, because other work slows the benchmark. It comes last, as it reads what examples.cs downloads.
(string Name, string[] Args)[] suites =
[
    ("cargo test", ["--no-fail-fast"]),
    ("dotnet run tests/firely.cs", []),
    ("dotnet run tests/validator.cs", args),
    ("dotnet run tests/mutations.cs", args),
    ("dotnet run tests/hl7.cs", []),
    ("dotnet run tests/examples.cs", []),
    ("dotnet run tests/fhirpath.cs", []),
    ("dotnet run tests/sql-on-fhir.cs", []),
    ("dotnet run tests/lost-tests-cases.cs", []),
    ("dotnet run poc/anonymizer/tests/compare.cs", []),
    ("dotnet run poc/validator/tests/compare.cs", []),
    ("dotnet run poc/table-maker/tests/compare.cs", []),
    ("cargo bench --bench speed", []),
];

var root = Path.GetDirectoryName(Check.Tests)!;
var logs = Path.Combine(root, "target", "report");
Directory.CreateDirectory(logs);
var failures = new List<string>();
foreach (var (name, extra) in suites)
{
    Console.Write($"{name,-31}  ");
    var clock = Stopwatch.StartNew();
    var (exitCode, lines) = Run([.. name.Split(' '), .. extra]);
    var log = Path.Combine(logs, Path.GetFileNameWithoutExtension(name.Split(' ')[^1]) + ".log");
    File.WriteAllLines(log, lines);

    var summary = Summary(lines);
    // Without a summary, it checked nothing, whatever it says.
    var passed = exitCode == 0 && summary != "";
    Console.WriteLine($"{(passed ? "passed" : "FAILED")}  {clock.Elapsed:mm\\:ss}  {summary}");
    if (!passed) failures.Add($"\nFAILED {name}, see {log}\n{string.Join("\n", Why(lines))}");
}
(string Name, string Why)[] leftOut =
[
    ("dotnet run tests/synthea.cs", "it takes about an hour"),
    ("dotnet run tests/fuzz.cs", "it takes about an hour"),
    ("dotnet run tests/terminology.cs", "it needs the network"),
];
foreach (var (name, why) in leftOut) Console.WriteLine($"{name,-31}  left out: {why}, so run it yourself");

foreach (var failure in failures) Console.WriteLine(failure);
Console.WriteLine($"\n{suites.Length - failures.Count} suites passed, {failures.Count} failed, {leftOut.Length} left out");
return failures.Count > 0 ? 1 : 0;

(int ExitCode, List<string> Lines) Run(string[] command)
{
    var lines = new List<string>();
    using var process = new Process
    {
        StartInfo = new(command[0], command[1..])
        {
            WorkingDirectory = root,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
        },
    };
    process.OutputDataReceived += Add;
    process.ErrorDataReceived += Add;
    process.Start();
    process.BeginOutputReadLine();
    process.BeginErrorReadLine();
    process.WaitForExit();
    return (process.ExitCode, lines);

    void Add(object _, DataReceivedEventArgs e)
    {
        lock (lines) if (e.Data is not null) lines.Add(e.Data);
    }
}

// What the suite counted, such as `394 files, 60 settled, 0 unsettled or stale`.
static string Summary(List<string> lines)
{
    var counts = lines.Where(line => Regex.IsMatch(line, @"^\d+ (files|tests|passed), ")).ToList();
    // The benchmark only prints a line per target, so count those: `5 met, 2 unknown: only Linux tells`.
    var targets = lines.Select(line => Regex.Match(line, " target .*  (met|MISSED|unknown.*)$")).Where(m => m.Success).ToList();
    if (targets.Count > 0) counts.Add(string.Join(", ", targets.CountBy(m => m.Groups[1].Value).Select(c => $"{c.Value} {c.Key}")));
    return string.Join("; ", counts);
}

// The first findings, or how it ended if it has none, such as when the validator is missing.
static IEnumerable<string> Why(List<string> lines)
{
    var findings = lines.Where(line => Regex.IsMatch(line, "^(UNSETTLED|STALE|FAIL|error)|(FAILED|MISSED)$")).ToList();
    return findings.Count > 0 ? findings.Take(20) : lines.Where(line => !Regex.IsMatch(line, "^(agrees|settled|ok) ")).TakeLast(10);
}
