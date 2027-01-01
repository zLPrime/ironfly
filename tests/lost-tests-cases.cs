#!/usr/bin/env dotnet
// Checks `tests/lost-tests.cs` on small repositories made for it: `dotnet run tests/lost-tests-cases.cs`.
// Then on the commit it exists for, e6caf1a, as docs/agent-rules.md tells it.

#:include check.cs
#:property PublishAot=false

using System.Diagnostics;
using System.Text;

const string OnlyA = "#[test]\nfn a() {\n    assert!(x);\n    assert_eq!(x, 1);\n}\n";
const string OnlyB = "#[test]\nfn b() {\n    y();\n}\n";
const string Two = OnlyA + "\n" + OnlyB;

var script = Path.Combine(Check.Tests, "lost-tests.cs");
// Once, as the cases run side by side.
if (Run("dotnet", Check.Tests, "build", script) is (not 0, var errors))
{
    Console.WriteLine(errors);
    return 1;
}
var failed = 0;
var count = 0;
var cases = new List<Action>();

// Each step is a commit: `file = text`, or `file` alone to delete it. The first is the base.
Case("nothing changes", [["tests/t.rs", Two], ["src/lib.rs", "fn c() {}\n"]]);
Case("a test goes", [["tests/t.rs", Two], ["tests/t.rs", OnlyA]], "b: gone");
Case("a new test doesn't make up for it", [["tests/t.rs", OnlyB], ["tests/t.rs", OnlyB.Replace("b()", "c()")]], "b: gone");
Case("a file goes", [["tests/t.rs", Two], ["tests/t.rs"]], "a: gone", "b: gone");
Case("a test moves", [["tests/t.rs", Two], ["tests/t.rs", OnlyA, "tests/u.rs", OnlyB]]);
Case("one of two with the same name goes", [["p/tests/t.rs", OnlyB, "q/tests/t.rs", OnlyB], ["q/tests/t.rs"]], "b: checks less");
Case("added and deleted within the branch", [["src/lib.rs", ""], ["tests/t.rs", Two], ["tests/t.rs", OnlyA]], "b: gone");
Case("brought back later", [["tests/t.rs", Two], ["tests/t.rs", OnlyA], ["tests/t.rs", Two]]);
Case("an assertion goes", [["tests/t.rs", Two], ["tests/t.rs", Two.Replace("    assert!(x);\n", "")]], "a: checks less");
Case("a test is ignored", [["tests/t.rs", Two], ["tests/t.rs", Two.Replace("#[test]\nfn b", "#[test]\n#[ignore = \"slow\"]\nfn b")]], "b: checks less");
Case("a test is ignored above", [["tests/t.rs", Two], ["tests/t.rs", Two.Replace("#[test]\nfn b", "#[ignore]\n#[test]\nfn b")]], "b: checks less");
Case("an ignored test goes", [["tests/t.rs", "#[test]\n#[ignore]\n" + "fn b() {}\n"], ["tests/t.rs", ""]], "b: gone");
Case("a test is commented out", [["tests/t.rs", OnlyB], ["tests/t.rs", "// " + OnlyB.TrimEnd().Replace("\n", "\n// ") + "\n"]], "b: gone");
Case("a test only loses its attribute", [["tests/t.rs", OnlyB], ["tests/t.rs", OnlyB.Replace("#[test]\n", "")]], "b: gone");
Case("a test in a module of src", [["src/l.rs", "mod tests {\n    /// Why.\n    #[test]\n    fn b() {\n        assert!(x);\n    }\n}\n"], ["src/l.rs", "mod tests {\n}\n"]], "b: gone");
Case("a case goes", [["tests/cases.txt", "# file\na | ok\nb | ok\n"], ["tests/cases.txt", "# file\n# b\na | ok\n"]], "tests/cases.txt: checks less");
Case("a case becomes todo", [["tests/cases.txt", "a | ok\nb | ok\n"], ["tests/cases.txt", "a | ok\ntodo b | ok\n"]], "tests/cases.txt: checks less");
Case("a case changes", [["tests/cases.txt", "a | ok\n"], ["tests/cases.txt", "a | INVALID\n"]]);
Case("a suite goes", [["tests/firely.cs", "x"], ["tests/firely.cs"]], "tests/firely.cs: gone");
Case("a test program without #[test] goes", [["tests/corpus.rs", "fn main() {}\n"], ["tests/corpus.rs"]], "tests/corpus.rs: gone");
Case("a helper without a main goes", [["tests/common/mod.rs", "fn c() {}\n"], ["tests/common/mod.rs"]]);
Case("an assertion is commented out", [["tests/t.rs", OnlyA], ["tests/t.rs", OnlyA.Replace("    assert!", "    // assert!")]], "a: checks less");
Case("a test is in a block comment", [["tests/t.rs", OnlyB], ["tests/t.rs", "/*\n" + OnlyB + "*/\n"]], "b: gone");
Case("a test is left out of the build", [["tests/t.rs", OnlyB], ["tests/t.rs", OnlyB.Replace("fn", "#[cfg(any())]\nfn")]], "b: checks less");
Case("an ignored test checks less", [["tests/t.rs", "#[ignore]\n" + OnlyA], ["tests/t.rs", "#[ignore]\n" + OnlyA.Replace("    assert!(x);\n", "")]], "a: checks less");
Case("a test may panic no more", [["tests/t.rs", OnlyB.Replace("fn", "#[should_panic]\nfn")], ["tests/t.rs", OnlyB]], "b: checks less");
Case("an attribute over several lines", [["tests/t.rs", OnlyB], ["tests/t.rs", OnlyB.Replace("fn", "#[expect(\n    clippy::panic,\n    reason = \"x\"\n)]\n\npub(crate) fn")]]);
Case("a test is emptied", [["tests/t.rs", Two], ["tests/t.rs", "#[test]\nfn a() {}\n\n" + OnlyB]], "a: checks less");
Case("a name that isn't ASCII", [["tests/żółw.cs", "x"], ["tests/żółw.cs"]], "tests/żółw.cs: gone");
// Main deletes `b` with a yes, and the branch takes that over, or a merge drops what only the branch has.
Merge("main's deletion is merged in", Two, OnlyA, Two, OnlyA);
Merge("a merge drops the branch's own test", OnlyA, OnlyA, Two, OnlyA, "b: gone");
Merge("a merge drops what main added to a test", OnlyB, OnlyB.Replace("y();", "assert!(y);"), OnlyB, OnlyB, "b: checks less");
Parallel.Invoke(new ParallelOptions { MaxDegreeOfParallelism = 8 }, [.. cases]);

// Two of the three checks went with their tests, and the third out of a test that stayed.
var found = Run("dotnet", Path.GetDirectoryName(Check.Tests)!, "run", "--no-build", script, "--", "e6caf1a^", "e6caf1a").Output;
var rewrite = found.Split("\n\n").FirstOrDefault(part => part.StartsWith("e6caf1a")) ?? "";
foreach (var test in new[] { "wrong_requests_are_refused: gone", "the_page_loads_nothing_from_elsewhere: gone", "other_sites_are_refused: checks less" })
    Expect($"e6caf1a, {test}", rewrite.Contains("  " + test), found);

// `.githooks/pre-commit`, with what a person agreed to lose.
Commit("a commit that loses nothing", null, true, git => git.Write("tests/t.rs", Two + OnlyB.Replace("b()", "c()")));
Commit("a commit without tests", null, true, git => git.Write("src.txt", "x"));
Commit("a commit that loses a test", null, false, git => git.Write("tests/t.rs", OnlyA));
Commit("one that a person agreed to", "b", true, git => git.Write("tests/t.rs", OnlyA));
Commit("a yes for another test", "a", false, git => git.Write("tests/t.rs", OnlyA));
Commit("a yes for one of two", "b", false, git => File.Delete(Path.Combine(git.Folder, "tests/t.rs")));
Commit("a yes for both", "a b", true, git => File.Delete(Path.Combine(git.Folder, "tests/t.rs")));
Commit("a merge of a deletion main agreed to", null, true, git =>
{
    git.Do("checkout", "-q", "-b", "side");
    git.Write("tests/t.rs", OnlyA);
    git.Commit();
    git.Do("checkout", "-q", "main");
    git.Do("merge", "-q", "--no-ff", "--no-commit", "side");
});
Commit("a merge that keeps only our side", null, false, git =>
{
    git.Do("checkout", "-q", "-b", "side");
    git.Write("tests/t.rs", Two + OnlyB.Replace("b()", "c()"));
    git.Commit();
    git.Do("checkout", "-q", "main");
    git.Do("merge", "-q", "--no-commit", "-s", "ours", "side");
});
Commit("the first commit of a branch", null, true, git => git.Do("checkout", "-q", "--orphan", "new"));
// A shallow clone, where the check can't run.
Commit("a check that fails", null, false, git =>
{
    git.Write("tests/t.rs", Two + "\n");
    File.Copy(Path.Combine(git.Folder, ".git/refs/heads/main"), Path.Combine(git.Folder, ".git/shallow"));
}, "The check for lost tests failed");

// `.claude/ask-tests-removed.sh`, which makes Claude Code ask the user.
Asks("TESTS_REMOVED=\\\"b\\\" git commit -m x", true);
Asks("$env:TESTS_REMOVED='b'; git commit -m x", true);
Asks("git commit --no-verify -m x", true);
Asks("git commit -nm x", true);
Asks("git -c core.hooksPath=/dev/null commit -m x", true);
Asks("gh pr edit 13 --add-label \\\"tests removed\\\"", true);
Asks("git commit -m \\\"Fix a; drop b\\\" -n", true);
Asks("git commit -m 'A & B' -an", true);
Asks("git -C folder commit -n -m x", true);
Asks("git config core.hooksPath other", true);
Asks("git config --unset core.hooksPath", true);
Asks("gh pr edit 13 --add-label tests\\\\ removed", true);
Asks("git commit -m x", false);
Asks("git commit -m \\\"Say -n in the docs\\\"", false);
Asks("git commit -m x\\ngit log --oneline -n 3", false);
Asks("git commit -qF - <<'E'\\nDon't stop\\nE\\nsed -n 1,5p f", false);
Asks("grep commit -rn src", false);
Asks("git log --grep commit -n 5", false);
Asks("grep -rn TESTS_REMOVED docs", false);
Asks("git config core.hooksPath", false);
Asks("git commit -m x -n", true);
Asks("git log -n 3", false);

Console.WriteLine($"\n{count} tests, {failed} failed");
return failed > 0 ? 1 : 0;

void Case(string name, string[][] commits, params string[] lost) => cases.Add(() => InRepository(name, lost, git =>
{
    foreach (var (i, files) in commits.Index())
    {
        for (var f = 0; f < files.Length; f += 2)
            if (f + 1 < files.Length) git.Write(files[f], files[f + 1]);
            else File.Delete(Path.Combine(git.Folder, files[f]));
        git.Commit();
        if (i == 0) git.Do("branch", "base");
    }
}));

// `start` is on both sides, `main` and `branch` are what each makes of it, and `merged` is the merge.
void Merge(string name, string start, string main, string branch, string merged, params string[] lost) => cases.Add(() => InRepository(name, lost, git =>
{
    git.Write("tests/t.rs", start);
    git.Commit();
    git.Do("branch", "base");
    git.Write("tests/t.rs", branch);
    git.Write("branch.txt", "");
    git.Commit();
    git.Do("checkout", "-q", "-b", "side", "base");
    git.Write("tests/t.rs", main);
    git.Write("main.txt", "");
    git.Commit();
    git.Do("branch", "-f", "base");
    git.Do("checkout", "-q", "main");
    git.Do("merge", "-q", "--no-commit", "-s", "ours", "side");
    git.Write("tests/t.rs", merged);
    git.Commit();
}));

void InRepository(string name, string[] lost, Action<Repository> fill)
{
    var folder = Directory.CreateTempSubdirectory("lost-tests-").FullName;
    var git = new Repository(folder);
    git.Do("init", "-q", "-b", "main");
    fill(git);
    var (exitCode, output) = Run("dotnet", folder, "run", "--no-build", script, "--", "base", "HEAD");
    var lines = output.Split('\n').Where(line => line.StartsWith("  ")).Select(line => line.Trim()).ToList();
    Expect(name, lines.Order().SequenceEqual(lost.Order()) && exitCode == (lost.Length > 0 ? 1 : 0), output);
    Delete(folder);
}

void Commit(string name, string? agreed, bool passes, Action<Repository> change, string says = "")
{
    var folder = Directory.CreateTempSubdirectory("lost-tests-").FullName;
    var git = new Repository(folder);
    git.Do("init", "-q", "-b", "main");
    git.Write("tests/t.rs", Two);
    git.Commit();
    change(git);
    git.Do("add", "-A");
    git.Do("config", "core.hooksPath", Path.Combine(Check.Tests, "../.githooks").Replace('\\', '/'));
    Environment.SetEnvironmentVariable("TESTS_REMOVED", agreed);
    var (exitCode, output) = Run("git", folder, "-c", "user.name=test", "-c", "user.email=test@example.org", "commit", "-m", "x");
    Expect(name, exitCode == 0 == passes && output.Contains(says), output);
    Delete(folder);
}

// `command` as it is in JSON.
void Asks(string command, bool asks)
{
    var start = new ProcessStartInfo("git", ["-c", "alias.ask=!sh .claude/ask-tests-removed.sh", "ask"])
    { WorkingDirectory = Path.GetDirectoryName(Check.Tests), RedirectStandardInput = true, RedirectStandardOutput = true };
    using var process = Process.Start(start)!;
    process.StandardInput.Write($$$"""{"tool_name":"Bash","tool_input":{"command":"{{{command}}}"}}""");
    process.StandardInput.Close();
    var output = process.StandardOutput.ReadToEnd();
    process.WaitForExit();
    Expect($"asks about {command}", process.ExitCode == 0 && output.Contains("\"permissionDecision\":\"ask\"") == asks, output);
}

static void Delete(string folder)
{
    // Git's own files are read-only, which Windows doesn't delete.
    foreach (var file in Directory.EnumerateFiles(folder, "*", SearchOption.AllDirectories)) File.SetAttributes(file, FileAttributes.Normal);
    Directory.Delete(folder, true);
}

void Expect(string name, bool right, string output)
{
    Interlocked.Increment(ref count);
    if (!right) Interlocked.Increment(ref failed);
    Console.WriteLine(right ? $"ok    {name}" : $"FAIL  {name}:\n{output}");
}

static (int ExitCode, string Output) Run(string program, string folder, params string[] args)
{
    using var process = Process.Start(new ProcessStartInfo(program, args) { WorkingDirectory = folder, RedirectStandardOutput = true, RedirectStandardError = true, StandardOutputEncoding = Encoding.UTF8 })!;
    var errors = process.StandardError.ReadToEndAsync();
    var output = (process.StandardOutput.ReadToEnd() + errors.Result).ReplaceLineEndings("\n");
    process.WaitForExit();
    return (process.ExitCode, output);
}

record Repository(string Folder)
{
    public void Write(string file, string text)
    {
        var path = Path.Combine(Folder, file);
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, text);
    }

    public void Commit()
    {
        Do("add", "-A");
        Do("commit", "-q", "--allow-empty", "-m", "x");
    }

    public void Do(params string[] args)
    {
        string[] settings = ["-c", "user.name=test", "-c", "user.email=test@example.org", "-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"];
        using var git = Process.Start(new ProcessStartInfo("git", [.. settings, .. args]) { WorkingDirectory = Folder })!;
        git.WaitForExit();
        if (git.ExitCode != 0) throw new InvalidOperationException($"git {string.Join(' ', args)}");
    }
}
