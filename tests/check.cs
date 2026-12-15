// What the checks in `tests/*.cs` share: reading the cases, and reporting findings.

using System.Runtime.CompilerServices;
using System.Text.RegularExpressions;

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

    /// Prints a line for each file, or for each of its findings:
    /// `agrees` when the tool agrees with `cases.txt`, `settled` for a disagreement `settled` lists,
    /// `UNSETTLED` for one it doesn't, and `STALE` for a `settled` entry the tool no longer reports.
    /// A finding's key, such as `patient/minimal.json` or `patient/minimal.json ele-1`, is what `settled` lists.
    public static int Report(List<(string File, List<(string Key, string Text)> Found)> files, HashSet<string> settled)
    {
        var diffs = 0;
        var unused = new HashSet<string>(settled);
        foreach (var (file, found) in files)
        {
            if (found.Count == 0) Console.WriteLine($"agrees     {file}");
            foreach (var (key, text) in found)
            {
                var known = settled.Contains(key);
                unused.Remove(key);
                if (!known) diffs++;
                Console.WriteLine($"{(known ? "settled" : "UNSETTLED"),-9}  {key}: {text}");
            }
        }
        foreach (var key in unused)
        {
            diffs++;
            Console.WriteLine($"STALE      {key}: settled, but no longer reported");
        }
        Console.WriteLine($"\n{files.Count} files, {settled.Count} settled, {diffs} unsettled or stale");
        return diffs > 0 ? 1 : 0;
    }

    /// Whether an error the validator reports at `at` is ours at `path`: there, or for an unrecognized property,
    /// at its parent, such as `Patient` with "Unrecognized property 'colour'".
    /// The validator writes `Bundle.entry[0].resource/*Patient/null*/.birthDate`, and `value.ofType(Quantity)` for `value[x]`.
    public static bool IsAt(string path, string at, string text)
    {
        at = Regex.Replace(at, @"/\*.*?\*/|\.ofType\(\w+\)|\[x\]", "");
        path = path.Replace("[x]", "");
        var dot = path.LastIndexOf('.');
        return at == path || (dot > 0 && at == path[..dot] && text.Contains($"'{path[(dot + 1)..]}"));
    }

    static string ThisFile([CallerFilePath] string path = "") => path;
}
