#!/usr/bin/env dotnet
// Fuzzes the parser and the round-trip, see docs/test-stand.md: `dotnet run tests/fuzz.cs`, for an hour,
// or for the minutes after `--`. Given a file instead, such as one it saved, tries only that.
// With `fhirpath` as the last argument, fuzzes FHIRPath instead.

#:include check.cs
#:property PublishAot=false

using System.Diagnostics;

var target = args.LastOrDefault() == "fhirpath" ? "fhirpath" : "round_trip";
var arg = args.FirstOrDefault(a => a != target) ?? "60";
var isFuzzing = int.TryParse(arg, out var minutes);
if (!isFuzzing && !File.Exists(arg))
{
    Console.WriteLine($"{arg} is neither minutes nor a file.");
    return 1;
}

var root = Path.GetDirectoryName(Check.Tests)!;
var inputs = Path.Combine(root, "fuzz", "corpus", target);
var findings = Path.Combine(root, "fuzz", "artifacts", target);
Directory.CreateDirectory(inputs);
if (target == "fhirpath")
{
    var cases = File.ReadLines(Path.Combine(root, "fhirpath", "tests", "cases.txt")).Where(line => line.Contains("=> "));
    foreach (var (line, i) in cases.Select((line, i) => (line, i)))
        File.WriteAllText(Path.Combine(inputs, $"case-{i}"), line);
}

// At most 64 KB each: otherwise the fuzzer makes texts as long as the 1 MB strings in the test files, which is far slower.
// A path needs far less.
string[] what = isFuzzing
    ? [inputs, .. target == "fhirpath" ? Array.Empty<string>() : [Check.Corpus], "--", $"-max_len={(target == "fhirpath" ? 256 : 65536)}", "-timeout=10", $"-max_total_time={minutes * 60}"]
    : [Path.GetFullPath(arg)];
var start = new ProcessStartInfo("cargo", ["+nightly", "fuzz", "run", target, .. what])
{
    WorkingDirectory = root,
    RedirectStandardError = true,
};
if (OperatingSystem.IsWindows() && AddressSanitizer() is var folder)
{
    if (folder is null)
    {
        Console.WriteLine("Needs the C++ AddressSanitizer, a component of the Visual Studio Installer.");
        return 1;
    }
    start.Environment["PATH"] = $"{folder};{start.Environment["PATH"]}";
}

// Ctrl+C reaches the fuzzer too. Wait for it to stop.
var isStopped = false;
Console.CancelKeyPress += (_, e) => e.Cancel = isStopped = true;

var began = DateTime.Now;
var next = began;
var tried = "0";
using var fuzzer = Process.Start(start)!;
while (fuzzer.StandardError.ReadLine() is { } line)
{
    // `#43148	REDUCE cov: 3022 ...` is the 43148th text. There are many such lines a second.
    if (line.StartsWith('#') && !line.StartsWith("##"))
    {
        tried = line[1..].Split('\t', ':')[0];
        if (DateTime.Now < next)
            continue;
        next = DateTime.Now.AddMinutes(1);
        Console.WriteLine($"{DateTime.Now:HH:mm} {tried} texts tried");
    }
    else if (!isStopped && !(isFuzzing && line is ['"' or '#', ..]) && !line.StartsWith("INFO:") && !line.Contains("NEW_FUNC"))
        Console.WriteLine(line);
}
fuzzer.WaitForExit();
if (!isFuzzing)
    return fuzzer.ExitCode;

var saved = new DirectoryInfo(findings) is { Exists: true } dir
    ? dir.GetFiles().Where(f => f.LastWriteTime >= began).ToList()
    : [];
// libFuzzer saves a text that took 10 s or more as slow-unit-, and goes on. A busy or sleeping machine does it too,
// and one over -timeout is a finding of its own, timeout-.
var slow = saved.Where(f => f.Name.StartsWith("slow-unit-")).ToList();
var found = saved.Except(slow).ToList();
Console.WriteLine($"\n{tried} texts tried in {(DateTime.Now - began).TotalMinutes:0} minutes, {found.Count} findings, {slow.Count} slow");
foreach (var file in found)
    Console.WriteLine($"FOUND {file.FullName}");
foreach (var file in slow)
    Console.WriteLine($"SLOW  {file.FullName}");
if (fuzzer.ExitCode != 0 && found.Count == 0 && !isStopped)
    Console.WriteLine("The fuzzer failed, see above. If nightly Rust or cargo-fuzz is missing:\n"
        + "  rustup toolchain install nightly --profile minimal\n  cargo install cargo-fuzz");
return isStopped && found.Count == 0 ? 0 : fuzzer.ExitCode;

/// The folder of the library that fuzzers need on Windows.
static string? AddressSanitizer()
{
    var installer = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86);
    var vswhere = Path.Combine(installer, "Microsoft Visual Studio", "Installer", "vswhere.exe");
    if (!File.Exists(vswhere))
        return null;
    var start = new ProcessStartInfo(vswhere,
        ["-products", "*", "-find", @"VC\Tools\MSVC\**\Hostx64\x64\clang_rt.asan_dynamic-x86_64.dll"])
    { RedirectStandardOutput = true };
    using var process = Process.Start(start)!;
    var found = process.StandardOutput.ReadToEnd().Split('\n', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries);
    return Path.GetDirectoryName(found.LastOrDefault());
}
