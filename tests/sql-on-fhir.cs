#!/usr/bin/env dotnet
// Evaluates the paths of SQL on FHIR's tests with `ironfly-fhirpath`: `dotnet run tests/sql-on-fhir.cs`.
// Downloads them into target the first time, and checks their hash.

#:include check.cs
#:include suite.cs
#:property PublishAot=false

using System.IO.Compression;
using System.Text.RegularExpressions;

const string Commit = "7fba7909f34b090059e2e715ee7e30df30fa7f9c";
var archive = await Suite.Download($"https://github.com/FHIR/sql-on-fhir.js/archive/{Commit}.zip",
    "bf99ab3877acf7f2d09dd4ac4f79c921538c447e6837b123dababbd037845938", "sql-on-fhir/source.zip");
if (archive is null) return 1;
var folder = Path.Combine(Path.GetDirectoryName(archive)!, "tests");
// Without what an older version had.
if (Directory.Exists(folder)) Directory.Delete(folder, true);
Directory.CreateDirectory(folder);
using (var zip = ZipFile.OpenRead(archive))
    foreach (var entry in zip.Entries.Where(e => Regex.IsMatch(e.FullName, @"^[^/]+/tests/[^/]+\.json$")))
        entry.ExtractToFile(Path.Combine(folder, entry.Name));

var log = Suite.Cargo("sql_on_fhir", "--ignored", "--nocapture");
Console.WriteLine(log);
return Regex.IsMatch(log, @"^\d+ passed, \d+ for later stages, 0 failed$", RegexOptions.Multiline)
    && log.Contains("test result: ok") ? 0 : 1;
