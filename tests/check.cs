// What the checks in `tests/*.cs` share: reading the cases, and reporting findings.

using System.Runtime.CompilerServices;
using System.Text.RegularExpressions;

static class Check
{
    public static readonly string Tests = Path.GetDirectoryName(ThisFile())!;
    public static readonly string Corpus = Path.Combine(Tests, "corpus");

    /// The validator's messages about structure: JSON, names, types, arrays and the formats of primitives. The rest is validation.
    public static readonly Regex Structural = new(
        "^(Unrecognized property|The property .* (must be|is invalid)|Array cannot be|Object must|Error parsing JSON|Invalid (JSON )?type|"
        + "Comments are not|A Comma|There is an extra comma|The JSON |Unable to find resourceType|Not a valid|If a date has|"
        + "The time .* not a valid|The value .* not a valid (Base64|decimal|integer)|The base64 content|Invalid Resource id|id value|"
        + "OIDs must|UUIDs must|URI values cannot|value |integer value|The code .* whitespace|Primitive types must|"
        + "Extensions are not allowed|Extension.url is)");

    /// Each case's file, without `todo`, and what it expects.
    public static List<(string File, string Expect)> Cases(string? folder = null) =>
        File.ReadLines(Path.Combine(folder ?? Corpus, "cases.txt"))
            .Where(line => line != "" && !line.StartsWith('#'))
            .Select(line => line.Split('|', StringSplitOptions.TrimEntries))
            .Select(fields => (fields[0].Split(' ')[^1], fields[1]))
            .ToList();

    /// Whether a file that `expect`s this parses: it is `ok`, or only `validate` reports its errors.
    public static bool Parses(string expect) => Regex.IsMatch(expect, "^(ok$|MISSING_ELEMENT|INVALID_REFERENCE|INVALID_CODE)");

    /// Prints a line for each file, or for each of its findings:
    /// `agrees` when the tool agrees with `cases.txt`, `settled` for a disagreement `settled` lists,
    /// `UNSETTLED` for one it doesn't, and `STALE` for a `settled` entry the tool no longer reports.
    /// A finding's key, such as `patient/minimal.json` or `patient/minimal.json ele-1`, is what `settled` lists.
    public static int Report(List<(string File, List<(string Key, string Text)> Found)> files, HashSet<string> settled, string what = "files")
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
        Console.WriteLine($"\n{files.Count} {what}, {settled.Count} settled, {diffs} unsettled or stale");
        return diffs > 0 ? 1 : 0;
    }

    /// Whether an error the validator reports at `at` is ours at `path`: there, or for an unrecognized property,
    /// at its parent, such as `Patient` with "Unrecognized property 'colour'".
    /// The validator writes `Bundle.entry[0].resource/*Patient/null*/.birthDate`, and `value.ofType(Quantity)` for `value[x]`.
    /// It leaves out a primitive's index, as in `Patient.name[0].given` for `given[1]`.
    /// A missing element is at its parent too: "Observation.code: minimum required = 1".
    public static bool IsAt(string path, string at, string text)
    {
        at = Regex.Replace(at, @"/\*.*?\*/|\.ofType\(\w+\)|\[x\]", "");
        path = path.Replace("[x]", "");
        var dot = path.LastIndexOf('.');
        if (Matches(path)) return true;
        if (dot < 0 || !Matches(path[..dot])) return false;
        var name = path[(dot + 1)..];
        return text.Contains($"'{name}") || Regex.IsMatch(text, $@"\.{Regex.Escape(name)}(\[x\])?: minimum required");

        bool Matches(string path) => Regex.IsMatch(at, "^" + Regex.Replace(path, @"\[(\d+)\]", @"(\[$1\])?") + "$");
    }

    static string ThisFile([CallerFilePath] string path = "") => path;
}
