#!/usr/bin/env dotnet
// Checks that the valid test files are valid FHIR, and that it finds each error of the files with several:
// `dotnet run tests/validator.cs`. Prints the HL7 validator's errors for each valid file, each error it misses,
// and UNSETTLED for one not settled below.
// Warnings are left out: they give advice, or need a terminology server.

#:property PublishAot=false
#:include check.cs
#:include run-validator.cs

// The validator reports an error, but the file belongs in our tests.
var settled = new HashSet<string>
{
    // ele-1 counts an element with only an id as empty. We reject only `{}`: https://hl7.org/fhir/R4/element.html
    "patient/missing-required.json ele-1",
    "metadata/array-null-value.json ele-1",
    "metadata/extension-value.json ele-1",
    "metadata/oid-and-uuid.json ele-1",
    // "A minimum cardinality of 1 does not ensure that valid data will be present": an extension is enough.
    // https://hl7.org/fhir/R4/conformance-rules.html#cardinality
    "missing/metadata-instead.json Terminology_TX_Code_ValueSet_MISSING",
    // "codes in this element SHALL be from the specified value set", and there is none:
    // https://hl7.org/fhir/R4/terminologies.html#required
    "code/only-extension.json Terminology_TX_Code_ValueSet_MISSING",
    // `question` is abstract: "only intended to be used as a selector for other concepts". So Firely and R4's XML schema,
    // where "the list of allowed codes will be fixed", leave it out: https://hl7.org/fhir/R4/codesystem-item-type.html
    "code/abstract.json INVALID_CODE Questionnaire.item[0].type",
    // Seconds may have fractions: https://hl7.org/fhir/R4/datatypes.html#time
    "primitive/time.json Type_Specific_Checks_DT_Time_Valid",
    // `urn:oid:1.2.3` and `urn:oid:0.1` match R4's pattern: https://hl7.org/fhir/R4/datatypes.html#oid
    "primitive/uri.json Type_Specific_Checks_DT_OID_Valid",
    "primitive/oid.json Type_Specific_Checks_DT_OID_Valid",
    "choice/extension-value-other.json Type_Specific_Checks_DT_OID_Valid",
    "metadata/oid-and-uuid.json Type_Specific_Checks_DT_OID_Valid",
    // A URI can have a query after a UUID: https://hl7.org/fhir/R4/datatypes.html#uri
    "primitive/uri-after-uuid.json Type_Specific_Checks_DT_UUID_Valid",
    // EUR is a currency, but looking it up needs a terminology server: https://hl7.org/fhir/R4/valueset-currencies.html
    "choice/extension-value-other.json UNABLE_TO_INFER_CODESYSTEM_UNKNOWN_SYSTEM",
    "choice/extension-value-other.json Terminology_TX_NoValid_16",
    // `HTTP://` is absolute too: https://hl7.org/fhir/R4/extensibility.html#Extension
    "extension/url-text.json Extension_EXT_URL_Absolute",
    // HL7's examples use extensions with no definition in R4. It should exist, but needn't:
    // https://hl7.org/fhir/R4/extensibility.html#Extension
    "official/json-edge-cases.json Extension_EXT_Unknown_NotHere",
    "official/json-edge-cases.json Type_Specific_Checks_DT_URL_Resolve",
    "official/observation-example-genetics-brcapat.json Extension_EXT_Unknown_NotHere",
    "official/observation-example-genetics-brcapat.json Type_Specific_Checks_DT_URL_Resolve",
    // HL7's example has an OID without `urn:oid:`: https://hl7.org/fhir/R4/datatypes.html#Identifier
    "official/json-edge-cases.json TYPE_SPECIFIC_CHECKS_DT_IDENTIFIER_IETF_SYSTEM_VALUE",
    // HL7's example has no date, which a profile requires: https://hl7.org/fhir/R4/bodytemp.html
    "official/observation-example-f202-temperature.json Validation_VAL_Profile_Minimum",
    // "In resources, a Reference always point to another resource", whose type a `type` alone tells too, by its name:
    // https://hl7.org/fhir/R4/references.html#Reference. It checks `type` only beside a `reference`.
    "reference/type.json INVALID_REFERENCE Observation.subject",
    "reference/type-url.json INVALID_REFERENCE Observation.subject",
    // These are wrong, but only following the reference tells: https://hl7.org/fhir/R4/references.html#contained.
    // Our spec leaves that out.
    "reference/not-followed.json Reference_REF_BadTargetType",

    // Errors it misses in the files with several.
    // Resource is abstract, so nothing is a Resource itself: https://hl7.org/fhir/R4/resource.profile.json
    "invalid/unsupported-resources-in-contained.json UNSUPPORTED_RESOURCE Patient.contained[2]",
    // "String property values can never be empty", even with metadata: https://hl7.org/fhir/R4/json.html
    "invalid/value-and-metadata-errors.json INVALID_PRIMITIVE Patient.name[0].given[0]",
    // "Markdown is a string, and subject to the same rules (e.g. length limit)": https://hl7.org/fhir/R4/datatypes.html#markdown
    "invalid/string-too-long.json INVALID_PRIMITIVE Observation.note[0].text",
};

var cases = Check.Cases();
var expected = cases.Where(c => Check.Parses(c.Expect)).ToList();
// It finds more errors than we do in these, because it also validates.
var several = cases.Where(c => c.Expect.Contains(", ")).Except(expected).ToList();

if (Validator.Run(Check.Corpus, [.. expected.Concat(several).Select(c => c.File)], args.FirstOrDefault()) is not { } errors) return 1;

var files = expected.Select(c => (c.File, Findings(c.File, c.Expect)))
    .Concat(several.Select(c => (c.File, Missed(c.File, c.Expect))))
    .ToList();
return Check.Report(files, settled);

// What it reports, except the errors we expect, and each of those it doesn't report.
List<(string Key, string Text)> Findings(string file, string expect)
{
    if (!errors.TryGetValue(file, out var found)) return [(file, "not validated")];
    var ours = expect == "ok" ? [] : expect.Split(", ");
    var others = found.Where(issue => !ours.Any(error => Validator.Reports(issue, error)));
    var missed = ours.Where(error => !found.Any(issue => Validator.Reports(issue, error)));
    return [.. others.Select(issue => ($"{file} {issue.Id}", issue.Text)), .. missed.Select(error => Miss(file, error))];
}

// Each of our errors, such as `UNKNOWN_ELEMENT Patient.colour`, that the validator doesn't report.
List<(string Key, string Text)> Missed(string file, string expect) =>
    errors.TryGetValue(file, out var found)
        ? [.. expect.Split(", ")
            .Where(error => !found.Any(issue => Reports(issue, error.Split(' ')[1])))
            .Select(error => Miss(file, error))]
        : [(file, "not validated")];

static (string Key, string Text) Miss(string file, string error) => ($"{file} {error}", "not reported by the validator");

// Rules about ids, references and Bundles are validation, so their errors don't count.
static bool Reports(Issue issue, string path)
{
    string[] validation = ["Resource_RES_ID_Missing", "CONTAINED_ORPHAN_DOM3", "bdl-5", "BUNDLE_BUNDLE_ENTRY_FULLURL_REQUIRED"];
    return !validation.Contains(issue.Id) && Check.IsAt(path, issue.At, issue.Text);
}
