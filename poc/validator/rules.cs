#!/usr/bin/env dotnet
// Writes poc/validator/rules.txt from the official R4 definitions: `dotnet run poc/validator/rules.cs`.
// Downloads them into target the first time, and checks their hash.

#:include ../../tests/check.cs
#:include ../../tests/suite.cs
#:property PublishAot=false

using System.IO.Compression;
using System.Text.Json;
using System.Text.RegularExpressions;

// The same as in meta/r4.cs.
var zip = await Suite.Download("https://hl7.org/fhir/R4/definitions.json.zip",
    "ecd74b1d57d86869992b4171e490d1a3fcebb8877110756b73f7be0f7159f534", "r4/definitions.json.zip");
if (zip is null) return 1;
using var archive = ZipFile.OpenRead(zip);
var lines = new List<string>
{
    "# The invariants of R4: name, severity, where it applies, and what it says. poc/validator/rules.cs writes it.",
};
foreach (var file in new[] { "profiles-types.json", "profiles-resources.json" })
{
    using var definitions = JsonDocument.Parse(archive.Entries.Single(entry => entry.Name == file).Open());
    foreach (var type in definitions.RootElement.GetProperty("entry").EnumerateArray().Select(entry => entry.GetProperty("resource")))
    {
        if (Text(type, "resourceType") != "StructureDefinition" || Text(type, "derivation") == "constraint") continue;
        var name = Text(type, "name");
        // Only the definitions have it. No resource is one.
        if (name == "MetadataResource") continue;
        foreach (var element in type.GetProperty("snapshot").GetProperty("element").EnumerateArray())
        {
            if (!element.TryGetProperty("constraint", out var constraints)) continue;
            var path = Text(element, "path");
            foreach (var rule in constraints.EnumerateArray())
            {
                // A snapshot repeats the rules of its base and of its elements' types, also for `extension`. Only a type of Quantity needs them, such as Age.
                var source = Text(rule, "source").Split('/')[^1];
                if (path.EndsWith(".extension") || source != "" && source != name && !(source == "Quantity" && path == name)) continue;
                var says = Regex.Replace(Text(rule, "human"), @"\s+", " ").Trim();
                lines.Add($"{Text(rule, "key"),-7}  {Text(rule, "severity"),-7}  {path}  {says}");
            }
        }
    }
}
File.WriteAllText(Path.Combine(Path.GetDirectoryName(Check.Tests)!, "poc/validator/rules.txt"), string.Join('\n', lines.Distinct()) + "\n");
Console.WriteLine($"{lines.Distinct().Count() - 1} rules");
return 0;

static string Text(JsonElement element, string name) => element.TryGetProperty(name, out var value) ? value.GetString()! : "";
