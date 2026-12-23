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

    /// Each missing required element, such as `Observation.code`, once and in order. `validate` reports these, not `parse`.
    /// An extension's url isn't among them, as `parse` needs it.
    public static List<string> Missing(byte[] json)
    {
        var reader = Reader(json);
        FhirJsonDeserializer.STRICT.TryDeserializeResource(ref reader, out var resource, out var issues);
        return [.. issues.Where(IsMissing)
            // At the root, it can write `$this.code`.
            .Select(i => ((ExtendedCodedException)i).InstancePath!.Replace("$this", resource!.TypeName))
            .Distinct().Order(StringComparer.Ordinal)];
    }

    /// The missing elements in what Ironfly reports, as Firely writes them: without `[x]`.
    public static List<string> Missing(string errors) =>
        [.. Regex.Matches(errors, @"MISSING_ELEMENT ([^\s,:]+)").Select(m => m.Groups[1].Value.Replace("[x]", ""))
            .Order(StringComparer.Ordinal)];

    // Our nesting limit; the default is 64.
    static Utf8JsonReader Reader(byte[] json) => new(json, new JsonReaderOptions { MaxDepth = 100 });

    static List<CodedException> Errors(ref Utf8JsonReader reader, out Resource? resource)
    {
        FhirJsonDeserializer.STRICT.TryDeserializeResource(ref reader, out resource, out var issues);
        return issues.Where(i => !IsMissing(i)).ToList();
    }

    static bool IsMissing(CodedException issue) =>
        issue.ErrorCode == "PVAL105" && !Regex.IsMatch(issue.Message, @"xtension\[\d+\]\.url'");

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
