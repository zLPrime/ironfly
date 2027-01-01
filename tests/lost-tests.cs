#!/usr/bin/env dotnet
// Lists the tests that a branch loses, and fails if there are any: `dotnet run tests/lost-tests.cs`.
// It looks at each commit of HEAD that `origin/main` doesn't have. For others: `dotnet run tests/lost-tests.cs -- <base> <head>`.
// What counts as lost: docs/test-stand.md.

using System.Diagnostics;
using System.Text;
using System.Text.RegularExpressions;

// A merge that isn't committed yet has two bases.
var from = args.Length > 1 ? args[..^1] : ["origin/main"];
var head = args.Length > 1 ? args[^1] : "HEAD";
// Of a file, by its hash: most stay the same from commit to commit.
var files = new Dictionary<string, Dictionary<string, int>>();
var trees = new Dictionary<string, Dictionary<string, int>>();

Console.OutputEncoding = Encoding.UTF8;
// Its oldest commits have no parents, so what they lose wouldn't show.
if (Git("rev-parse", "--is-shallow-repository").Trim() == "true") throw new InvalidOperationException("needs the whole history");
var commits = Git(["rev-list", "--reverse", "--topo-order", "--parents", head, .. from.Select(commit => "^" + commit)]).Split('\n', StringSplitOptions.RemoveEmptyEntries);
var end = Tests(Git("rev-parse", head).Trim());
var total = 0;
foreach (var line in commits)
{
    var (commit, parents) = (line.Split(' ')[0], line.Split(' ')[1..]);
    var now = Tests(commit);
    var fork = parents.Length > 1 ? Tests(Git("merge-base", parents[0], parents[1]).Trim()) : [];
    var lost = parents.SelectMany(parent => Tests(parent)
            .Where(test => now.GetValueOrDefault(test.Key) < test.Value && end.GetValueOrDefault(test.Key) < test.Value)
            // A merge may take over what the other side did to a test that both had.
            .Where(test => !(fork.TryGetValue(test.Key, out var before) && before != now.GetValueOrDefault(test.Key)
                && parents.Any(other => Tests(other).GetValueOrDefault(test.Key) == now.GetValueOrDefault(test.Key)))))
        .Select(test => test.Key).Distinct().Order(StringComparer.Ordinal).ToList();
    if (lost.Count == 0) continue;
    total += lost.Count;
    Console.WriteLine(Git("log", "-1", "--format=%h %s", commit).Trim());
    foreach (var test in lost)
        Console.WriteLine($"  {test}: {(end.ContainsKey(test) ? "checks less" : "gone")}");
    Console.WriteLine();
}
Console.WriteLine($"{commits.Length} commits, {total} lost tests");
return total > 0 ? 1 : 0;

// Each test of a commit, and how much it checks. Only a fall matters, so the number has no unit.
// The name has no path, so that a test can move.
Dictionary<string, int> Tests(string commit)
{
    if (trees.TryGetValue(commit, out var tests)) return tests;
    tests = [];
    // `100644 blob 5a76f5b…	tests/corpus.rs`
    foreach (Match file in Regex.Matches(Git("-c", "core.quotePath=false", "ls-tree", "-r", "--full-tree", commit), @"^\d+ blob (\w+)\t(.+)$", RegexOptions.Multiline))
    {
        var (hash, path) = (file.Groups[1].Value, file.Groups[2].Value);
        if (!Regex.IsMatch(path, @"\.rs$|(^|/)tests/(.+/)?([^/]+\.(cs|mjs)|cases\.txt)$")) continue;
        if (!files.TryGetValue(path + hash, out var inFile)) files[path + hash] = inFile = InFile(path, hash);
        foreach (var (test, checks) in inFile) tests[test] = tests.GetValueOrDefault(test) + checks;
    }
    return trees[commit] = tests;
}

Dictionary<string, int> InFile(string path, string hash)
{
    if (Regex.IsMatch(path, @"\.(cs|mjs)$")) return new() { [path] = 1 };
    var text = Git("cat-file", "blob", hash);
    if (path.EndsWith("cases.txt"))
        return new() { [path] = text.Split('\n').Count(line => line.Trim() != "" && !Regex.IsMatch(line, @"^\s*(#|todo\b)")) };

    text = Regex.Replace(text, @"^[ \t]*/\*[\s\S]*?\*/", "", RegexOptions.Multiline);
    var tests = new Dictionary<string, int>();
    // Its attributes and comments, its name, and its body up to the brace below `fn`, as rustfmt puts it.
    foreach (Match test in Regex.Matches(text,
        @"^(?<above>(?:[ \t]*(?:#\[[^\]]*\].*|//.*)?\n)+)(?<indent>[ \t]*)(?:pub(?:\(\w+\))? )?fn (?<name>\w+)(?<body>.*\}[ \t]*$|.*(?:\n(?!\k<indent>\}).*)*)", RegexOptions.Multiline))
    {
        var above = test.Groups["above"].Value;
        if (!Regex.IsMatch(above, @"^\s*#\[test\]", RegexOptions.Multiline)) continue;
        // One that is ignored, or left out of some builds, still counts, as `tests/sql-on-fhir.cs` runs one.
        // But no number of assertions makes up for that.
        var always = !Regex.IsMatch(above, @"^\s*#\[(cfg\b|[^\]]*\bignore\b)", RegexOptions.Multiline);
        var asserts = Regex.Count(test.Groups["body"].Value, @"^(?!\s*//).*?\bassert\w*!", RegexOptions.Multiline);
        var checks = 1 + asserts + (above.Contains("#[should_panic") ? 1 : 0) + (always ? 1000 : 0);
        var name = test.Groups["name"].Value;
        tests[name] = tests.GetValueOrDefault(name) + checks;
    }
    // Such as `tests/corpus.rs`, which runs its cases itself.
    if (tests.Count == 0 && Regex.IsMatch(path, "(^|/)(tests|fuzz_targets)/") && Regex.IsMatch(text, @"^(fn main\(|fuzz_target!)", RegexOptions.Multiline))
        tests[path] = 1;
    return tests;
}

static string Git(params string[] args)
{
    var start = new ProcessStartInfo("git", args) { RedirectStandardOutput = true, StandardOutputEncoding = Encoding.UTF8 };
    using var git = Process.Start(start)!;
    var output = git.StandardOutput.ReadToEnd().ReplaceLineEndings("\n");
    git.WaitForExit();
    // Otherwise a wrong name would look like a branch without commits.
    return git.ExitCode == 0 ? output : throw new InvalidOperationException($"git {string.Join(' ', args)}");
}
