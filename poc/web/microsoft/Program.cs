// Microsoft's anonymizer as a service: `POST /anonymize` with `{"rules":"…","input":"…"}`, both the text of a file.
// The answer is the result, or with the status 422 what is wrong. Nothing is logged, as an error can quote the input.

using Microsoft.Health.Fhir.Anonymizer.Core;
using Microsoft.Health.Fhir.Anonymizer.Core.AnonymizerConfigurations;
using Newtonsoft.Json;

AnonymizerEngine.InitializeFhirPathExtensionSymbols();
var builder = WebApplication.CreateSlimBuilder(args);
builder.Logging.ClearProviders();
// As much as the website takes. The default is 30 MB.
builder.WebHost.ConfigureKestrel(server => server.Limits.MaxRequestBodySize = 50_000_000);
var app = builder.Build();
app.MapPost("/anonymize", (Request request) =>
{
    try
    {
        // As in a file, either may start with a byte order mark.
        var (text, input) = (request.Rules.TrimStart('\uFEFF'), request.Input.TrimStart('\uFEFF'));
        // A path with thousands of parentheses overflows the stack, which ends the process.
        for (var json = new JsonTextReader(new StringReader(text)); json.Read();)
            if (json.Value is string { Length: > 2000 }) throw new ArgumentException("A path or value in the rules has over 2000 characters.");
        var rules = AnonymizerConfigurationManager.CreateFromSettingsInJson(text);
        // Its command line takes the names of the file and folder. Without any, the days would differ from there.
        rules.SetDateShiftKeyPrefix(rules.GetParameterConfiguration().DateShiftScope switch
        {
            DateShiftScope.File => "input.json",
            DateShiftScope.Folder => "in",
            _ => "",
        });
        return Results.Text(new AnonymizerEngine(rules).AnonymizeJson(input, new() { IsPrettyOutput = true }), "application/json");
    }
    catch (Exception e)
    {
        return Results.Text(string.Join('\n', Messages(e)), statusCode: 422);
    }
});
app.Run();

// Such as `The input FHIR resource is invalid`, then `Encountered unknown element 'nam' at location ..`.
static IEnumerable<string> Messages(Exception? e)
{
    for (; e is not null; e = e.InnerException) yield return e.Message;
}

record Request(string Rules, string Input);
