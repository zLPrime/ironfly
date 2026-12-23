#!/usr/bin/env dotnet
// Round-trips the test files through the Firely SDK: `dotnet run tests/firely.cs`.
// Prints what Firely did with each file, and UNSETTLED for a disagreement not settled below.

#:package Hl7.Fhir.R4@6.10.0
#:include check.cs
#:include firely-round-trip.cs
#:property PublishAot=false

// Firely disagrees, but R4 agrees with us.
var settled = new HashSet<string>
{
    // A Patient needs no elements: https://hl7.org/fhir/R4/patient.html#resource
    "patient/minimal.json",
    // Without any elements, an Observation lacks its required ones, but isn't empty: https://hl7.org/fhir/R4/json.html#resources
    "observation/missing-required.json",
    // Whitespace is significant: https://hl7.org/fhir/R4/json.html#primitive
    "primitive/base64-binary.json",
    // Exponents are allowed: https://hl7.org/fhir/R4/datatypes.html#decimal
    "primitive/decimal.json",
    "official/observation-decimal.json",
    // A canonical may have a version appended, also to a UUID: https://hl7.org/fhir/R4/datatypes.html#canonical
    "primitive/canonical-uuid.json",
    // "Leap Seconds are allowed": https://hl7.org/fhir/R4/datatypes.html#dateTime
    "primitive/leap-second.json",
    // A choice is a single element: https://hl7.org/fhir/R4/formats.html#choice
    "invalid/value-and-other-metadata.json",
    // Nulls fill out both arrays: https://hl7.org/fhir/R4/json.html#primitive
    "invalid/metadata-length.json",
    // A null marks an item with no value, or no metadata: https://hl7.org/fhir/R4/json.html#primitive
    "metadata/array-null-value.json",
    "metadata/array-null-metadata.json",
    // An id is a plain string, with no extensions: https://hl7.org/fhir/R4/resource.profile.json
    "invalid/metadata-on-id.json",
    // So is an extension's url: https://hl7.org/fhir/R4/extension.profile.json
    "invalid/metadata-on-url.json",
    // "The id element does not have extensions itself": https://hl7.org/fhir/R4/element.html#id
    "invalid/metadata-on-element-id.json",
    // An xhtml div has no extensions either, and R4's JSON schema has no `_div`: https://hl7.org/fhir/R4/xhtml.profile.json
    "invalid/metadata-on-div.json",
    // Seconds must be provided: https://hl7.org/fhir/R4/datatypes.html#time
    "invalid/time-no-seconds.json",
    "invalid/date-time-no-seconds.json",
    // "Markdown content SHALL NOT contain Unicode character points below 32": https://hl7.org/fhir/R4/datatypes.html#markdown
    "invalid/markdown-control-character.json",
    // "UUIDs SHALL be sent using lowercase letters": https://hl7.org/fhir/R4/datatypes.html#id
    "invalid/id-uuid-upper-case.json",
    // "Primitive types other than string SHALL NOT have leading or trailing whitespace". Firely drops it:
    // https://hl7.org/fhir/R4/datatypes.html#representations
    "invalid/base64-outer-space.json",
    // A URI has no spaces: https://hl7.org/fhir/R4/datatypes.html#uri
    "invalid/uri-space.json",
    "invalid/url-space.json",
    "invalid/canonical-space.json",
    // A uri is any URI reference, so more may follow a UUID: https://hl7.org/fhir/R4/datatypes.html#uri
    "primitive/uri-after-uuid.json",
    // Either a value or nested extensions: https://hl7.org/fhir/R4/extensibility.html#extension
    "invalid/extension-no-content.json",
    "invalid/extension-value-and-nested.json",
    // "The url SHALL be a URL, not a URN", and absolute except in a part of a complex extension:
    // https://hl7.org/fhir/R4/extensibility.html#extension
    "invalid/extension-relative-url.json",
    "invalid/extension-urn.json",

    // "one of the Coding values SHALL be from the specified value set", and text "is not an acceptable substitute":
    // https://hl7.org/fhir/R4/terminologies.html#required. Firely checks only elements of type code.
    "code/concept-unknown.json validate",
    "code/concept-other-system.json validate",
    "code/concept-no-system.json validate",
    "code/concept-no-code.json validate",
    "code/concept-text.json validate",
    "code/concept-only-extension.json validate",

    // Where the errors are. A key ending in `paths` is a file where we or Firely find errors in several places.
    // resourceType tells the parser the type, so without a valid one, the elements can't be checked:
    // https://hl7.org/fhir/R4/json.html#resources. Firely checks them anyway, and gives a missing one no path.
    "invalid/no-resource-type.json paths",
    "invalid/no-resource-type-with-errors.json paths",
    "invalid/type-for-resource.json paths",
    "invalid/unknown-resource-with-errors.json paths",
    "invalid/nested-no-resource-type.json paths",
    "invalid/nested-empty-resource.json paths",
    "invalid/nested-string-resource.json paths",
    "invalid/nested-type-for-resource.json paths",
    "invalid/nested-no-resource-type-with-errors.json paths",
    "invalid/nested-resource-type-number-with-errors.json paths",
    "invalid/nested-unknown-resource-with-errors.json paths",
    // The same, and Firely calls {"resourceType": "Patient"} empty, but a Patient needs no elements:
    // https://hl7.org/fhir/R4/patient.html#resource
    "invalid/missing-resource-types-in-entries.json paths",
    // Firely gives an abstract type no path: it can't make a Resource. Resource is abstract: https://hl7.org/fhir/R4/resource.html
    "invalid/unsupported-resources-in-contained.json paths",
    // An element with an error isn't checked inside, so it has one error. R4 asks for an array, a primitive,
    // or an object with content, and gives what's inside the wrong one no meaning: https://hl7.org/fhir/R4/json.html#repeat,
    // https://hl7.org/fhir/R4/json.html#primitive. Firely checks inside anyway.
    "invalid/object-for-primitive.json paths",
    "invalid/empty-extension.json paths",
    "invalid/failed-element-not-checked.json paths",
    // The same for an element its type doesn't have: https://hl7.org/fhir/R4/extensibility.html#modifierExtension
    "invalid/domain-elements-on-bundle.json paths",
    "invalid/modifier-extension-on-types.json paths",
    // "The contained element SHALL NOT have extensions on it", so this is one unknown element:
    // https://hl7.org/fhir/R4/references.html#contained. Firely finds it twice, at the Patient and with no path.
    "invalid/metadata-on-resource.json paths",
    // Nulls fill out both arrays, so arrays of different lengths are one error, and their items aren't checked:
    // https://hl7.org/fhir/R4/json.html#primitive
    "invalid/metadata-length-with-errors.json paths",
    // A choice is a single element, so a second one is an error at value[x], and isn't checked:
    // https://hl7.org/fhir/R4/formats.html#choice. Firely names the object that holds it.
    "invalid/three-values.json paths",
    "invalid/errors-in-entries.json paths",
    "invalid/second-choice-not-checked.json paths",
    // Properties never have null values, so a null is an error at its item, counted from 0:
    // https://hl7.org/fhir/R4/json.html#xml. Firely names the array, and for [null], an item 1.
    "invalid/null-in-object-array.json paths",
    "invalid/null-resource.json paths",
    "invalid/invalid-types-in-items.json paths",
    // Arrays are never empty, so the error is the element's: https://hl7.org/fhir/R4/json.html#xml.
    // Firely names an item 0 that isn't there.
    "invalid/empty-array.json paths",
    "invalid/empty-primitive-array.json paths",
    "invalid/three-cardinalities.json paths",
    // Either a value or nested extensions, and a url: https://hl7.org/fhir/R4/extensibility.html#extension.
    // Firely checks only the url, and names it rather than the extension.
    "invalid/invalid-extensions-in-items.json paths",
    "invalid/value-and-metadata-errors.json paths",
    // "Property names SHALL be unique": https://hl7.org/fhir/R4/json.html. After a duplicate, what the object means is
    // "unpredictable" (https://www.rfc-editor.org/rfc/rfc8259#section-4), so we stop. Firely goes on.
    "invalid/duplicate-key-with-errors.json paths",
};

var files = Check.Cases()
    .Select(c => (c.File, Disagreement(c.File, c.Expect)))
    .ToList();
return Check.Report(files, settled);

static List<(string Key, string Text)> Disagreement(string file, string expect)
{
    var json = File.ReadAllBytes(Path.Combine(Check.Corpus, file));
    var got = Firely.RoundTrip(json);
    var parses = Check.Parses(expect);
    // It calls a code with a wrong space, such as " male", one outside its value set.
    var agrees = parses ? got == "ok" : got.StartsWith("rejected") || Firely.Invalid(json).Any(e => e.StartsWith("INVALID_CODE"));
    if (!agrees) return [(file, $"expected {expect}, got {got}")];
    if (parses)
    {
        var (invalid, theirs) = (Firely.Invalid(expect), Firely.Invalid(json));
        if (invalid.SequenceEqual(theirs)) return [];
        return [($"{file} validate", $"Ironfly: {string.Join(", ", invalid)}; Firely: {string.Join(", ", theirs)}")];
    }

    // Where either finds errors in several places, they should be the same places.
    // Firely's paths have no [x]: `Observation.value`.
    var ours = expect.Split(", ").Select(e => e.Split(' ').ElementAtOrDefault(1)?.Replace("[x]", "") ?? "")
        .Distinct().Order().ToList();
    var firely = Firely.ErrorPaths(json).Order().ToList();
    if ((ours.Count < 2 && firely.Count < 2) || ours.SequenceEqual(firely)) return [];
    return [($"{file} paths", $"Ironfly at {string.Join(", ", ours)}; Firely at {string.Join(", ", firely)}")];
}
