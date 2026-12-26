#!/usr/bin/env dotnet
// Runs the HL7 validator on each .json file of a folder, and writes its OperationOutcomes to another, under the same names:
// `dotnet run poc/validator/hl7.cs -- <input folder> <output folder>`. Exits with 0 if it ran, whatever it found.

#:include ../../tests/check.cs
#:include ../../tests/run-validator.cs
#:property PublishAot=false

if (args is not [var input, var output])
{
    Console.Error.WriteLine("usage: dotnet run poc/validator/hl7.cs -- <input folder> <output folder>");
    return 2;
}
List<string> files = [.. Directory.EnumerateFiles(input, "*.json").Select(file => Path.GetFileName(file)!).Order(StringComparer.Ordinal)];
if (Validator.Outcomes(input, files, java: null) is not { } outcomes) return 1;
Directory.CreateDirectory(output);
foreach (var (file, outcome) in outcomes) File.WriteAllText(Path.Combine(output, file), outcome.GetRawText());
return 0;
