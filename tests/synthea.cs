#!/usr/bin/env dotnet
// Validates Synthea's sample patients with the HL7 validator: `dotnet run tests/synthea.cs`. It takes about an hour.
// Run `tests/examples.cs` first: it downloads them, and checks that Ironfly and Firely accept them all.
// Prints UNSETTLED for an error about structure, which Ironfly should have found too.

#:property PublishAot=false
#:include check.cs
#:include run-validator.cs

var folder = Path.GetFullPath(Path.Combine(Check.Tests, "../target/synthea/synthea_sample_data_fhir_r4_nov2021/fhir"));
var files = Directory.GetFiles(folder, "*.json").Select(path => Path.GetFileName(path)!).Order(StringComparer.Ordinal).ToList();
if (Validator.Run(folder, files, args.FirstOrDefault()) is not { } errors) return 1;
return Check.Report([.. files.Select(file => (file, Findings(file)))], []);

List<(string Key, string Text)> Findings(string file) =>
    errors.TryGetValue(file, out var found)
        ? [.. found.Where(issue => Check.Structural.IsMatch(issue.Text)).Select(issue => ($"{file} {issue.Id}", $"{issue.At}: {issue.Text}"))]
        : [(file, "not validated")];
