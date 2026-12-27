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
var types = new[] { "profiles-types.json", "profiles-resources.json" }
    .SelectMany(file => JsonDocument.Parse(archive.Entries.Single(entry => entry.Name == file).Open()).RootElement.GetProperty("entry").EnumerateArray())
    .Select(entry => entry.GetProperty("resource")).Where(type => Text(type, "resourceType") == "StructureDefinition").ToList();
// A profile's own rules: `sqty-1` of SimpleQuantity. No element has the other one, MoneyQuantity.
var profiles = types.Where(type => Text(type, "derivation") == "constraint")
    .ToDictionary(type => Text(type, "url"), type => Rules(Elements(type).First()).Where(rule => Text(rule, "source") == "").ToList());
foreach (var type in types)
{
    if (Text(type, "derivation") == "constraint") continue;
    var name = Text(type, "name");
    // Only the definitions have it. No resource is one.
    if (name == "MetadataResource") continue;
    foreach (var element in Elements(type))
    {
        var path = Text(element, "path");
        foreach (var rule in Rules(element))
        {
            // A snapshot repeats the rules of its base and of its elements' types, also for `extension`. Only a type of Quantity needs them, such as Age.
            var source = Text(rule, "source").Split('/')[^1];
            if (path.EndsWith(".extension") || source != "" && source != name && !(source == "Quantity" && path == name)) continue;
            Add(rule, path);
        }
        // `Range.low` is a Quantity with the profile SimpleQuantity.
        foreach (var profile in List(element, "type").SelectMany(type => List(type, "profile")))
            foreach (var rule in profiles[profile.GetString()!]) Add(rule, path);
    }
}
File.WriteAllText(Path.Combine(Path.GetDirectoryName(Check.Tests)!, "poc/validator/rules.txt"), string.Join('\n', lines.Distinct()) + "\n");
Console.WriteLine($"{lines.Distinct().Count() - 1} rules");
return 0;

void Add(JsonElement rule, string path)
{
    var says = Regex.Replace(Text(rule, "human"), @"\s+", " ").Trim();
    lines.Add($"{Text(rule, "key"),-7}  {Text(rule, "severity"),-7}  {path}  {says}");
}

static IEnumerable<JsonElement> Elements(JsonElement type) => type.GetProperty("snapshot").GetProperty("element").EnumerateArray();
static IEnumerable<JsonElement> Rules(JsonElement element) => List(element, "constraint");
static IEnumerable<JsonElement> List(JsonElement element, string name) => element.TryGetProperty(name, out var items) ? items.EnumerateArray() : [];
static string Text(JsonElement element, string name) => element.TryGetProperty(name, out var value) ? value.GetString()! : "";
