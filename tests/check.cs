// What `tests/firely.cs`, `tests/validator.cs` and `tests/examples.cs` share: reading the cases, and reporting findings.

using System.Runtime.CompilerServices;

static class Check
{
    public static readonly string Tests = Path.GetDirectoryName(ThisFile())!;
    public static readonly string Corpus = Path.Combine(Tests, "corpus");

    /// Each case's file, without `todo`, and what it expects.
    public static List<(string File, string Expect)> Cases() =>
        File.ReadLines(Path.Combine(Corpus, "cases.txt"))
            .Where(line => line != "" && !line.StartsWith('#'))
            .Select(line => line.Split('|', StringSplitOptions.TrimEntries))
            .Select(fields => (fields[0].Split(' ')[^1], fields[1]))
            .ToList();

    /// Prints each file's findings, with DIFF for one not settled, or settled but no longer found.
    /// A finding's key, such as `patient/minimal.json` or `patient/minimal.json ele-1`, is what `settled` lists.
    public static int Report(List<(string File, List<(string Key, string Text)> Found)> files, HashSet<string> settled)
    {
        var diffs = 0;
        var unused = new HashSet<string>(settled);
        foreach (var (file, found) in files)
        {
            if (found.Count == 0) Console.WriteLine($"ok    {file}");
            foreach (var (key, text) in found)
            {
                var known = settled.Contains(key);
                unused.Remove(key);
                if (!known) diffs++;
                Console.WriteLine($"{(known ? "ok  " : "DIFF")}  {key}: {text}");
            }
        }
        foreach (var key in unused)
        {
            diffs++;
            Console.WriteLine($"DIFF  {key}: settled, but not reported");
        }
        Console.WriteLine($"\n{files.Count} files, {settled.Count} settled, {diffs} to settle");
        return diffs > 0 ? 1 : 0;
    }

    static string ThisFile([CallerFilePath] string path = "") => path;
}
