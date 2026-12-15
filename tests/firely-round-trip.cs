// What `tests/firely.cs` and `tests/examples.cs` share: round-tripping a file through Firely.

using System.Text.Json;
using System.Text.RegularExpressions;
using Hl7.Fhir.Model;
using Hl7.Fhir.Serialization;
using Hl7.Fhir.Utility;

static class Firely
{
    /// "ok", or what Firely did instead, such as "rejected: ..." or "changed: ...".
    public static string RoundTrip(byte[] json) => RoundTrip(json, out _);

    /// Also the resource Firely read, to use only if the answer is "ok".
    public static string RoundTrip(byte[] json, out Resource? resource)
    {
        resource = null;
        try
        {
            var reader = Reader(json);
            var errors = Errors(ref reader, out resource);
            if (resource is null || errors.Count > 0)
                return "rejected: " + string.Join(" ", errors.Select(i => i.Message));
            reader.Read(); // Throws if anything follows the resource.

            using var output = new MemoryStream();
            using (var writer = new Utf8JsonWriter(output))
                FhirJsonSerializer.Default.Serialize(resource!, writer, null);

            var options = new JsonDocumentOptions { MaxDepth = 100 };
            using var before = JsonDocument.Parse(json, options);
            using var after = JsonDocument.Parse(output.ToArray(), options);
            return Same(before.RootElement, after.RootElement) ? "ok" : $"changed: {after.RootElement}";
        }
        // Firely can't make a resource of an abstract type, such as DomainResource, or write one where a list belongs.
        catch (Exception e) when (e is JsonException or InvalidOperationException or NotSupportedException or CodedException)
        {
            return "rejected: " + e.Message;
        }
    }

    /// Where Firely found errors, such as `Patient.name[0]`, each once, or none if it gave up.
    public static List<string> ErrorPaths(byte[] json)
    {
        try
        {
            var reader = Reader(json);
            return [.. Errors(ref reader, out _).Select(e => (e as ExtendedCodedException)?.InstancePath ?? "").Distinct()];
        }
        catch (Exception e) when (e is JsonException or InvalidOperationException or NotSupportedException)
        {
            return [];
        }
    }

    // Our nesting limit; the default is 64.
    static Utf8JsonReader Reader(byte[] json) => new(json, new JsonReaderOptions { MaxDepth = 100 });

    static List<CodedException> Errors(ref Utf8JsonReader reader, out Resource? resource)
    {
        FhirJsonDeserializer.STRICT.TryDeserializeResource(ref reader, out resource, out var issues);
        // PVAL105 is a missing required element, which is validation: https://hl7.org/fhir/R4/validation.html
        // An extension's url is the exception: https://hl7.org/fhir/R4/extensibility.html#extension
        return issues
            .Where(i => i.ErrorCode != "PVAL105" || Regex.IsMatch(i.Message, @"xtension\[\d+\]\.url'"))
            .ToList();
    }

    // Ignores property order and whitespace, but not number text.
    static bool Same(JsonElement a, JsonElement b) =>
        a.ValueKind == b.ValueKind && a.ValueKind switch
        {
            JsonValueKind.Object => a.GetPropertyCount() == b.GetPropertyCount()
                && a.EnumerateObject().All(p => b.TryGetProperty(p.Name, out var v) && Same(p.Value, v)),
            JsonValueKind.Array => a.GetArrayLength() == b.GetArrayLength()
                && a.EnumerateArray().Zip(b.EnumerateArray(), Same).All(same => same),
            JsonValueKind.String => a.GetString() == b.GetString(),
            _ => a.GetRawText() == b.GetRawText(),
        };
}
