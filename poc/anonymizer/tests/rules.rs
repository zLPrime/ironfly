//! What each rule does to a small resource. `poc/anonymizer/tests/compare.cs` runs Microsoft's own tests.

#![allow(clippy::unwrap_used)]

use ironfly_anonymizer::Rules;
use same_json::same_json;

#[path = "../../../tests/same_json/mod.rs"]
mod same_json;

/// 2026-12-25.
const TODAY: i64 = 20812;

const REDACTED: &str = r#""meta":{"security":[{"system":"http://terminology.hl7.org/CodeSystem/v3-ObservationValue","code":"REDACTED","display":"redacted"}]}"#;

/// Rules without parameters: `Patient.name redact`.
fn rules(rules: &[&str]) -> String {
    let rules = rules.iter().map(|rule| {
        let (path, method) = rule.rsplit_once(' ').unwrap();
        format!(r#"{{"path":"{path}","method":"{method}"}}"#)
    });
    let rules = rules.collect::<Vec<_>>().join(",");
    format!(r#"{{"fhirPathRules":[{rules}]}}"#)
}

fn run(rules: &str, json: &str) -> Result<String, Vec<String>> {
    Rules::new(rules).unwrap().anonymize(json, TODAY)
}

/// `Rules` has no `Debug`, as it holds keys, so no `unwrap_err` either.
fn mistakes(rules: &str) -> Vec<String> {
    Rules::new(rules).err().unwrap()
}

/// `REDACTED` in `expected` stands for the label.
#[track_caller]
fn check(rules: &str, json: &str, expected: &str) {
    let got = run(rules, json).unwrap();
    let expected = expected.replace("REDACTED", REDACTED);
    assert!(
        same_json(&got, &expected),
        "\n     got {got}\nexpected {expected}"
    );
}

#[test]
fn the_first_rule_that_matches_decides() {
    let rules = rules(&[
        "nodesByType('HumanName').use keep",
        "nodesByType('HumanName') redact",
        "Patient.name.use redact",
    ]);
    check(
        &rules,
        r#"{"resourceType":"Patient","active":true,"name":[{"use":"official","family":"Chalmers"},{"text":"Jim"}],"contact":[{"name":{"text":"Ann"},"gender":"female"}]}"#,
        r#"{"resourceType":"Patient",REDACTED,"active":true,"name":[{"use":"official"}],"contact":[{"gender":"female"}]}"#,
    );
}

#[test]
fn nothing_to_do_changes_nothing() {
    let json = r#"{"resourceType":"Observation","valueQuantity":{"value":75.50},"note":[{"text":"a\nb"}]}"#;
    check(
        &rules(&["Patient.name redact", "Observation keep"]),
        json,
        json,
    );
    check(&rules(&[]), json, json);
}

#[test]
fn a_choice_matches_whatever_its_type() {
    for value in [r#""valueString":"x""#, r#""valueQuantity":{"value":75.50}"#] {
        let json = r#"{"resourceType":"Observation","status":"final",VALUE,"component":[{"id":"a",VALUE}]}"#;
        check(
            &rules(&["Observation.value redact"]),
            &json.replace("VALUE", value),
            &r#"{"resourceType":"Observation",REDACTED,"status":"final","component":[{"id":"a",VALUE}]}"#
                .replace("VALUE", value),
        );
        check(
            &rules(&["Observation.component.value redact"]),
            &json.replace("VALUE", value),
            &r#"{"resourceType":"Observation",REDACTED,"status":"final",VALUE,"component":[{"id":"a"}]}"#
                .replace("VALUE", value),
        );
    }
}

/// As in Ironfly's own `get`: matching nothing would leak it.
#[test]
fn a_choice_also_matches_by_its_name_in_json() {
    check(
        &rules(&["Observation.valueString redact"]),
        r#"{"resourceType":"Observation","status":"final","valueString":"x"}"#,
        r#"{"resourceType":"Observation",REDACTED,"status":"final"}"#,
    );
}

#[test]
fn where_filters() {
    let json = r#"{"resourceType":"Patient","address":[{"city":"KeepTest","line":["1"]},{"city":"Other","line":["2"]},{"line":["3"]}]}"#;
    check(
        &rules(&[
            "Patient.nodesByType('Address').where(city='KeepTest') keep",
            "Patient.address redact",
        ]),
        json,
        r#"{"resourceType":"Patient",REDACTED,"address":[{"city":"KeepTest","line":["1"]}]}"#,
    );
    check(
        &rules(&["Patient.address.where(city.exists()).line redact"]),
        json,
        r#"{"resourceType":"Patient",REDACTED,"address":[{"city":"KeepTest"},{"city":"Other"},{"line":["3"]}]}"#,
    );
}

/// `where(birthDate='2000')` never holds in FHIRPath, so it would hide a mistake.
#[test]
fn where_compares_only_text() {
    let rules = rules(&["Patient.where(birthDate='2000') redact"]);
    let errors = run(&rules, r#"{"resourceType":"Patient","birthDate":"2000"}"#).unwrap_err();
    assert_eq!(
        errors,
        ["Patient.where(birthDate='2000'): birthDate is a date, not text"]
    );
}

#[test]
fn metadata_of_a_primitive_goes_with_it() {
    check(
        &rules(&["Patient.name.given redact"]),
        r#"{"resourceType":"Patient","name":[{"family":"A","given":["B",null],"_given":[null,{"extension":[{"url":"http://example.org/x","valueString":"C"}]}]}]}"#,
        r#"{"resourceType":"Patient",REDACTED,"name":[{"family":"A"}]}"#,
    );
    // What stays keeps its place beside its value.
    let json = r#"{"resourceType":"Patient","name":[{"given":["A","B",null],"_given":[null,{"id":"b"},{"id":"c"}]}]}"#;
    check(&rules(&["Patient.name keep"]), json, json);
}

#[test]
fn an_extension_without_url_or_value_is_removed() {
    let json = r#"{"resourceType":"Patient","active":true,"extension":[{"url":"http://example.org/x","valueString":"A"},{"url":"http://example.org/y","valueBoolean":true}]}"#;
    let expected = r#"{"resourceType":"Patient",REDACTED,"active":true,"extension":[{"url":"http://example.org/y","valueBoolean":true}]}"#;
    check(&rules(&["nodesByType('string') redact"]), json, expected);
    check(
        &rules(&["nodesByType('uri') redact"]),
        json,
        r#"{"resourceType":"Patient",REDACTED,"active":true}"#,
    );
}

#[test]
fn each_nested_resource_is_anonymized() {
    let person = r#""name":[{"family":"A"}]"#;
    check(
        &rules(&["Patient.name redact"]),
        &format!(
            r#"{{"resourceType":"Bundle","type":"collection","entry":[{{"resource":{{"resourceType":"Patient","id":"1",{person}}}}},{{"resource":{{"resourceType":"Practitioner",{person}}}}},{{"resource":{{"resourceType":"Condition","contained":[{{"resourceType":"Patient","id":"2",{person}}}]}}}}]}}"#
        ),
        &format!(
            r#"{{"resourceType":"Bundle",REDACTED,"type":"collection","entry":[{{"resource":{{"resourceType":"Patient",REDACTED,"id":"1"}}}},{{"resource":{{"resourceType":"Practitioner",{person}}}}},{{"resource":{{"resourceType":"Condition",REDACTED,"contained":[{{"resourceType":"Patient","id":"2"}}]}}}}]}}"#
        ),
    );
}

/// Not what is inside it: a nested resource has rules of its own.
#[test]
fn a_whole_resource_can_be_redacted() {
    check(
        &rules(&["Bundle redact"]),
        r#"{"resourceType":"Bundle","id":"b","type":"collection","entry":[{"fullUrl":"http://example.org/1","resource":{"resourceType":"Patient","id":"1"}}]}"#,
        r#"{"resourceType":"Bundle",REDACTED,"entry":[{"resource":{"resourceType":"Patient","id":"1"}}]}"#,
    );
}

#[test]
fn labels_come_after_those_that_are_there() {
    let label = r#"{"system":"http://terminology.hl7.org/CodeSystem/v3-ObservationValue","code":"REDACTED","display":"redacted"}"#;
    let other = r#"{"code":"other"}"#;
    let json = |security: &str| {
        format!(
            r#"{{"resourceType":"Patient","meta":{{"versionId":"1","security":[{security}]}},"active":true}}"#
        )
    };
    let rules = rules(&["Patient.name redact"]);
    let name = |json: String| json.replace("true}", r#"true,"name":[{"family":"A"}]}"#);
    for before in [other.into(), format!("{other},{label}")] {
        let got = run(&rules, &name(json(&before))).unwrap();
        assert!(same_json(&got, &json(&format!("{other},{label}"))), "{got}");
    }
}

#[test]
fn what_it_cannot_follow_is_an_error() {
    let unsupported = [
        "name",
        "Patient.name[0]",
        "Patient.name.first()",
        "Patient..name",
        "Patient.",
        "",
        "DomainResource.text",
        "nodesByName('telecom')",
        "nodesByType('HumanName'",
        "nodesByType(\\\"HumanName\\\")",
        // Its elements would match, but not one that isn't nested.
        "nodesByType('Patient')",
        "Patient.address.where(city='A' or city='B')",
        "Patient.address.where(city!='A')",
        "Patient.address.where(city)",
        "Patient.address.where(period.start.exists())",
        "Patient.name | Patient.address",
        "Patient.deceased.ofType(boolean)",
    ];
    for path in unsupported {
        let errors = mistakes(&rules(&[&format!("{path} redact")]));
        assert_eq!(errors.len(), 1, "{path}");
        assert!(errors.concat().contains("path"), "{path}: {errors:?}");
    }
    for method in ["encrypt", "perturb", "custom"] {
        let errors = mistakes(&rules(&[&format!("Patient.name {method}")]));
        assert_eq!(
            errors,
            [format!("fhirPathRules[0]: method {method} isn't supported")]
        );
    }
}

#[test]
fn every_mistake_in_the_rules_is_reported() {
    let errors = mistakes(
        r#"{"fhirVersion":"STU3","fhirPathRules":[{"path":"Patient.name"},{"path":5,"method":"keep"},{"path":"Patient","method":"keep","where":"x"}],"parameters":{"dateShiftScope":"folder","enablePartialAgesForRedact":"yes","dateShiftKey":1,"restrictedZipCodeTabulationAreas":[1],"colour":1},"rules":[]}"#,
    );
    assert_eq!(
        errors,
        [
            "fhirVersion: STU3 isn't supported, only R4",
            "fhirPathRules[0]: no method",
            "fhirPathRules[1]: path isn't text",
            "fhirPathRules[2]: where isn't supported",
            "parameters: dateShiftScope folder isn't supported, only resource",
            "parameters: enablePartialAgesForRedact isn't true or false",
            "parameters: dateShiftKey isn't text",
            "parameters: restrictedZipCodeTabulationAreas isn't an array of text",
            "parameters: colour isn't supported",
            "rules isn't supported",
        ]
    );
    for (json, error) in [
        ("[]", "the rules aren't an object"),
        ("{}", "no fhirPathRules"),
        (r#"{"fhirPathRules":{}}"#, "fhirPathRules isn't an array"),
        (
            r#"{"fhirPathRules":[5]}"#,
            "fhirPathRules[0] isn't an object",
        ),
        // The last one would silently win.
        (
            r#"{"fhirPathRules":[{"path":"Patient","path":"Group","method":"keep"}]}"#,
            "DUPLICATE_KEY: duplicate key path",
        ),
    ] {
        assert_eq!(mistakes(json), [error]);
    }
    assert!(mistakes("{").concat().starts_with("MALFORMED_JSON: "));
}

/// Microsoft's own files start with one.
#[test]
fn rules_may_start_with_a_byte_order_mark() {
    assert!(Rules::new(&format!("\u{feff}{}", rules(&["Patient redact"]))).is_ok());
}

#[test]
fn a_method_ignores_case_as_in_microsofts_sample() {
    check(
        &rules(&["Patient.name Redact"]),
        r#"{"resourceType":"Patient","active":true,"name":[{"family":"A"}]}"#,
        r#"{"resourceType":"Patient",REDACTED,"active":true}"#,
    );
}

#[test]
fn a_wrong_resource_is_an_error() {
    let errors = run(
        &rules(&["Resource redact"]),
        r#"{"resourceType":"Patient","active":"yes","birthDate":"yesterday"}"#,
    );
    assert_eq!(
        errors.unwrap_err(),
        [
            "INVALID_TYPE Patient.active: not a boolean",
            "INVALID_PRIMITIVE Patient.birthDate: not a valid date",
        ]
    );
}

const PERTURBED: &str = r#""meta":{"security":[{"code":"PERTURBED","display":"exact value is replaced with another exact value"}]}"#;

const PARTS: &str = r#"{"fhirPathRules":[{"path":"Resource","method":"redact"}],"parameters":{"enablePartialDatesForRedact":true,"enablePartialAgesForRedact":true,"enablePartialZipCodesForRedact":true,"restrictedZipCodeTabulationAreas":["036","059"]}}"#;

fn shift(path: &str) -> String {
    format!(
        r#"{{"fhirPathRules":[{{"path":"{path}","method":"dateShift"}}],"parameters":{{"dateShiftKey":"123","dateShiftScope":"resource"}}}}"#
    )
}

/// What the rules make of it.
fn birth_date(rules: &str, date: &str) -> Option<String> {
    let json = format!(r#"{{"resourceType":"Patient","id":"example","birthDate":"{date}"}}"#);
    let got = ironfly::parse(&run(rules, &json).unwrap()).unwrap();
    got.get("birthDate").map(|d| d.text().unwrap().into_owned())
}

/// Microsoft's tests have the id `example`, this key, and 41 days.
#[test]
fn a_date_moves_by_days_that_depend_on_the_id_and_the_key() {
    let rules = shift("Patient.birthDate");
    for (before, after) in [
        ("2000-01-01", "2000-02-11"),
        ("2023-12-31", "2024-02-10"),
        ("2024-01-31", "2024-03-12"),
        ("2023-01-31", "2023-03-13"),
    ] {
        assert_eq!(birth_date(&rules, before).unwrap(), after);
    }
    check(
        &rules,
        r#"{"resourceType":"Patient","id":"other","birthDate":"2000-01-01"}"#,
        &r#"{"resourceType":"Patient",PERTURBED,"id":"other","birthDate":"2000-02-01"}"#
            .replace("PERTURBED", PERTURBED),
    );
}

#[test]
fn a_time_becomes_0_and_keeps_its_offset() {
    let json = |time: &str, day: &str| {
        format!(
            r#"{{"resourceType":"Patient","id":"example",META"deceasedDateTime":"{day}T{time}"}}"#
        )
    };
    for (before, after) in [
        ("01:01:01-01:00", "00:00:00-01:00"),
        ("23:59:60Z", "00:00:00Z"),
        ("12:34:56.789+05:30", "00:00:00.000+05:30"),
    ] {
        check(
            &shift("nodesByType('dateTime')"),
            &json(before, "2000-01-01").replace("META", ""),
            &json(after, "2000-02-11").replace("META", &format!("{PERTURBED},")),
        );
    }
}

/// A whole file moves together, so that the order of its dates stays.
#[test]
fn nested_resources_move_by_the_days_of_the_outermost() {
    check(
        &shift("nodesByType('date')"),
        r#"{"resourceType":"Bundle","id":"example","type":"collection","entry":[{"resource":{"resourceType":"Patient","id":"other","birthDate":"2000-01-01"}}]}"#,
        &r#"{"resourceType":"Bundle",PERTURBED,"id":"example","type":"collection","entry":[{"resource":{"resourceType":"Patient",PERTURBED,"id":"other","birthDate":"2000-02-11"}}]}"#
            .replace("PERTURBED", PERTURBED),
    );
}

#[test]
fn a_date_is_redacted_if_it_has_no_day_or_is_over_89_years_ago() {
    let without_parts = shift("Patient.birthDate");
    let with_parts = without_parts.replace(
        r#""dateShiftKey""#,
        r#""enablePartialDatesForRedact":true,"dateShiftKey""#,
    );
    for (before, after) in [
        ("2000-01", Some("2000")),
        ("2000", Some("2000")),
        ("1936-12-25", None),
    ] {
        assert_eq!(birth_date(&without_parts, before), None);
        assert_eq!(
            birth_date(&with_parts, before).as_deref(),
            after,
            "{before}"
        );
    }
    // The day before they turn 90.
    assert_eq!(birth_date(&with_parts, "1936-12-26").unwrap(), "1937-02-05");
}

#[test]
fn redact_can_leave_the_year() {
    for (before, after) in [
        ("2000-05-06", Some("2000")),
        ("2000", Some("2000")),
        ("1936-12-26", Some("1936")),
        ("1936-12-25", None),
        ("1936", None),
        ("1937", Some("1937")),
    ] {
        assert_eq!(birth_date(PARTS, before).as_deref(), after, "{before}");
    }
}

/// An instant needs a time: https://hl7.org/fhir/R4/datatypes.html#instant
#[test]
fn redact_leaves_no_part_of_an_instant() {
    check(
        PARTS,
        r#"{"resourceType":"Patient","meta":{"lastUpdated":"2020-01-01T00:00:00Z"},"deceasedDateTime":"2020-01-01T00:00:00Z"}"#,
        r#"{"resourceType":"Patient",REDACTED,"deceasedDateTime":"2020"}"#,
    );
}

#[test]
fn redact_can_leave_an_age_up_to_89() {
    for (before, after) in [
        ("89", true),
        ("4.50", true),
        ("89.5", false),
        ("90", false),
        ("1e2", false),
    ] {
        let json = format!(
            r#"{{"resourceType":"Condition","subject":{{"display":"x"}},"onsetAge":{{"value":{before},"unit":"a"}}}}"#
        );
        let onset = match after {
            true => format!(r#","onsetAge":{{"value":{before}}}"#),
            false => String::new(),
        };
        check(
            PARTS,
            &json,
            &format!(r#"{{"resourceType":"Condition",REDACTED{onset}}}"#),
        );
    }
}

#[test]
fn redact_can_leave_the_start_of_a_postal_code() {
    let abstracted = r#"{"system":"http://terminology.hl7.org/CodeSystem/v3-ObservationValue","code":"ABSTRED","display":"abstracted"}"#;
    for (before, after) in [
        ("98052", "98000"),
        ("98052-1234", "98000-0000"),
        ("03612", "00000"),
        ("SW1A 1AA", "SW1A 0AA"),
        ("98", "98"),
    ] {
        check(
            PARTS,
            &format!(r#"{{"resourceType":"Patient","address":[{{"postalCode":"{before}"}}]}}"#),
            &format!(
                r#"{{"resourceType":"Patient","meta":{{"security":[{abstracted}]}},"address":[{{"postalCode":"{after}"}}]}}"#
            ),
        );
    }
}

/// Microsoft's tool makes up a random one, which nobody can repeat or notice.
#[test]
fn a_method_needs_its_key() {
    let rules = |method: &str, parameters: &str| {
        format!(
            r#"{{"fhirPathRules":[{{"path":"Patient.id","method":"{method}"}}],"parameters":{{{parameters}}}}}"#
        )
    };
    for (method, key) in [
        ("dateShift", "dateShiftKey"),
        ("cryptoHash", "cryptoHashKey"),
    ] {
        for parameters in ["".into(), format!(r#""{key}":"""#)] {
            assert_eq!(
                mistakes(&rules(method, &parameters)),
                [format!("parameters: {method} needs a {key}")]
            );
        }
        assert_eq!(
            mistakes(&rules(method, &format!(r#""{key}":1"#))),
            [format!("parameters: {key} isn't text")]
        );
    }
    let both = all(&["dateShift", "cryptoHash"]
        .map(|method| format!(r#"{{"path":"Patient.id","method":"{method}"}}"#)));
    assert_eq!(
        mistakes(&both),
        [
            "parameters: dateShift needs a dateShiftKey",
            "parameters: cryptoHash needs a cryptoHashKey",
        ]
    );
}

const HASHED: &str = r#""meta":{"security":[{"system":"http://terminology.hl7.org/CodeSystem/v3-ObservationValue","code":"CRYTOHASH","display":"cryptographic hash function"}]}"#;

/// Hashes these paths with the key `123`.
fn hash(paths: &[&str]) -> String {
    let paths: Vec<_> = paths.iter().map(|p| format!("{p} cryptoHash")).collect();
    let paths: Vec<_> = paths.iter().map(String::as_str).collect();
    rules(&paths).replacen('{', r#"{"parameters":{"cryptoHashKey":"123"},"#, 1)
}

#[test]
fn a_hash_replaces_a_text() {
    let json = r#"{"resourceType":"Patient","id":"23","active":true,"name":[{"text":"Zoë"}]}"#;
    let expected = format!(
        r#"{{"resourceType":"Patient",{HASHED},"id":"c846593cc9ec1e3a2126c5aa321f8e1c2246f976ffd8f1b9c0fe75a1e26c985d","active":true,"name":[{{"text":"7eddb366b4025d260413b062ebefee467d5ff819f33645d2845c8cd26918eb9b"}}]}}"#
    );
    check(&hash(&["Patient.id", "Patient.name.text"]), json, &expected);
    // The key is UTF-8 too.
    let got = run(&hash(&["Patient.id"]).replace("123", "ключ"), json).unwrap();
    let id = "e893c70e291538d1e93f6b4ae14542a52750d6d5d5aed991123927d6bbec60ae";
    assert!(got.contains(id), "{got}");
}

#[test]
fn a_hashed_reference_still_leads_to_its_resource() {
    let id = "c846593cc9ec1e3a2126c5aa321f8e1c2246f976ffd8f1b9c0fe75a1e26c985d";
    let p1 = "a10e6bee4fbeb6a7804153c25688dd4dd7b9c2a005417136026350fc33ac609f";
    let long = "a".repeat(64);
    for (reference, expected) in [
        ("Patient/23", format!("Patient/{id}")),
        ("Patient/23/_history/2", format!("Patient/{id}/_history/2")),
        (
            "http://x.org/fhir/Patient/23/_history/2",
            format!("http://x.org/fhir/Patient/{id}/_history/2"),
        ),
        (
            "https://x.org:80/a%20$b/Patient/23",
            format!("https://x.org:80/a%20$b/Patient/{id}"),
        ),
        (
            &format!("Patient/{long}"),
            "Patient/a37304a0b19814e4f3dce6ef5a19d0f429877b3e314bb1859cc38b77ddf3542c".into(),
        ),
        ("#p1", format!("#{p1}")),
        ("#", "#".into()),
        (
            "urn:uuid:c757873d-ec9a-4326-a141-556f43239520",
            "urn:uuid:24970eb3f915e516a2b5241c0d6979097a6357a13b89612c6a54b8ab5479df34".into(),
        ),
        (
            "urn:oid:1.2.3",
            "urn:oid:e7ea06ca8045d63c3a4c7355a36ca96926d4664e4160542e882a0e28be422bfb".into(),
        ),
        // Any other: the whole text.
        (
            "Nonsense/23",
            "b2426e2776a86a1fe690ea620c288b21c26bb42d1a530ea1a9937b3cd04c976e".into(),
        ),
        (
            "Patient/a_b",
            "29dfddbf1d2a075f814f37a5a4de7ed0c89f5bbf0afb29efb87e03aed3372e4f".into(),
        ),
        (
            "Patient?identifier=5",
            "ce707adf35b1d73085d10cd7a13133655803d969df6aa9433d99107c10ea8300".into(),
        ),
        (
            &format!("Patient/{long}a"),
            "8592b32f834edcff4c5ac9ffec657cef17b9c26876dd0dbbebbed706951f287c".into(),
        ),
        (
            "Patient/23/_history/a_b",
            "87b8be53cfc213daf90dea588a8764d5d676c09bdab15b9c864a5ce1ce9f8ef4".into(),
        ),
        (
            "/Patient/23",
            "e1593f05321ed4f2ba273951d9b68f7d2023c74ec83e17bbe6455041de0ea0fa".into(),
        ),
        (
            "ftp://x.org/Patient/23",
            "3e172271e2119d82f8ffe4b84a929f02fbe47c72484249a45e4050815e976492".into(),
        ),
        // Otherwise the first id stays readable.
        (
            "http://x.org/fhir/Patient/23/Observation/5",
            "29884a64df737edf2ea81d41aeac1545c085be24333e49c28ea57cabc8ae1955".into(),
        ),
        // A hyphen isn't in the list of the spec.
        (
            "http://x-y.org/fhir/Patient/23",
            "ac4189d786c49584ad28fc9cfed8cd7346d9ac69e33064626ebbf73a3a326735".into(),
        ),
    ] {
        let json = |label: &str, reference: &str| {
            format!(
                r#"{{"resourceType":"Observation",{label}"status":"final","subject":{{"reference":"{reference}"}}}}"#
            )
        };
        check(
            &hash(&["nodesByType('Reference').reference"]),
            &json("", reference),
            &json(&format!("{HASHED},"), &expected),
        );
    }
}

#[test]
fn a_contained_resource_and_its_reference_get_the_same_hash() {
    let p1 = "a10e6bee4fbeb6a7804153c25688dd4dd7b9c2a005417136026350fc33ac609f";
    let json = |label: &str, id: &str| {
        format!(
            r##"{{"resourceType":"Observation",{label}"status":"final","contained":[{{"resourceType":"Patient","id":"{id}"}}],"subject":{{"reference":"#{id}"}}}}"##
        )
    };
    check(
        &hash(&["Resource.id", "nodesByType('Reference').reference"]),
        &json("", "p1"),
        &json(&format!("{HASHED},"), p1),
    );
}

#[test]
fn a_hash_replaces_each_text_inside_an_element() {
    check(
        &hash(&["Observation.subject"]),
        r#"{"resourceType":"Observation","status":"final","subject":{"reference":"Patient/23","type":"Patient","display":"Ann"}}"#,
        &format!(
            r#"{{"resourceType":"Observation",{HASHED},"status":"final","subject":{{"reference":"Patient/c846593cc9ec1e3a2126c5aa321f8e1c2246f976ffd8f1b9c0fe75a1e26c985d","type":"bec39219c3666e0d1edb6c5ea079d3ebe18d2b149153cd3f5933bb48f87dea5a","display":"845f706eb991097cf3049f971c3f49e18972c36312889fceb64b0521997ec3a5"}}}}"#
        ),
    );
}

/// A `url` must be absolute: https://hl7.org/fhir/R4/extensibility.html#Extension
#[test]
fn an_extension_inside_a_hashed_element_is_an_error() {
    let json = r#"{"resourceType":"Observation","status":"final","subject":{"display":"Ann","extension":[{"url":"http://example.org/x","valueString":"yes"}]}}"#;
    assert_eq!(
        run(&hash(&["Observation.subject"]), json).unwrap_err(),
        ["INVALID_EXTENSION Observation.subject.extension[0]: the url is not absolute"]
    );
    // An earlier rule can keep it.
    let rules = hash(&["Observation.subject"]).replacen(
        "[{",
        r#"[{"path":"Observation.subject.extension","method":"keep"},{"#,
        1,
    );
    assert!(run(&rules, json).is_ok());
}

/// Microsoft's tool writes `"birthDate": "c846…"`, which isn't R4.
#[test]
fn a_date_a_number_or_a_boolean_cannot_hold_a_hash() {
    for (field, type_name) in [
        (r#""valueDateTime":"2000-01-01""#, "dateTime"),
        (r#""valueTime":"12:00:00""#, "time"),
        (r#""valueInteger":5"#, "integer"),
        (r#""valueQuantity":{"value":7.5}"#, "decimal"),
        (r#""valueBoolean":true"#, "boolean"),
    ] {
        let json = format!(r#"{{"resourceType":"Observation","status":"final",{field}}}"#);
        assert_eq!(
            run(&hash(&["Observation.value"]), &json).unwrap_err(),
            [format!(
                "Observation.value: cryptoHash only works on text, not on a {type_name}"
            )]
        );
    }
    // Without a value there is nothing to hash.
    let json = r#"{"resourceType":"Patient","_birthDate":{"id":"23"}}"#;
    check(
        &hash(&["Patient.birthDate"]),
        json,
        &format!(
            r#"{{"resourceType":"Patient",{HASHED},"_birthDate":{{"id":"c846593cc9ec1e3a2126c5aa321f8e1c2246f976ffd8f1b9c0fe75a1e26c985d"}}}}"#
        ),
    );
}

#[test]
fn the_label_of_a_hash_comes_after_abstracted_and_before_perturbed() {
    let rules = r#"{"fhirPathRules":[{"path":"Patient.birthDate","method":"dateShift"},{"path":"Patient.id","method":"cryptoHash"},{"path":"Patient.address.postalCode","method":"redact"},{"path":"Patient.name","method":"redact"}],"parameters":{"dateShiftKey":"123","cryptoHashKey":"123","enablePartialZipCodesForRedact":true}}"#;
    let json = r#"{"resourceType":"Patient","id":"23","name":[{"family":"A"}],"birthDate":"2000-01-01","address":[{"postalCode":"12345"}]}"#;
    let got = run(rules, json).unwrap();
    let places = ["REDACTED", "ABSTRED", "CRYTOHASH", "PERTURBED"].map(|code| got.find(code));
    assert!(
        places.iter().all(Option::is_some) && places.is_sorted(),
        "{got}"
    );
}

const SUBSTITUTED: &str = r#""meta":{"security":[{"code":"SUBSTITUTED","display":"exact value is replaced with a predefined value"}]}"#;

fn substitute(path: &str, with: &str) -> String {
    format!(r#"{{"path":"{path}","method":"substitute","replaceWith":{with}}}"#)
}

fn all(rules: &[String]) -> String {
    format!(r#"{{"fhirPathRules":[{}]}}"#, rules.join(","))
}

#[test]
fn substitute_replaces_a_value_and_all_inside_it() {
    let json = r#"{"resourceType":"Patient","multipleBirthInteger":3,"name":[{"use":"official","family":"A","_family":{"id":"f"},"given":["B","C","D"]},{"text":"E"}]}"#;
    let names = |name: &str| {
        r#"{"resourceType":"Patient",LABEL,"multipleBirthInteger":3,"name":[NAMES]}"#
            .replace("LABEL", SUBSTITUTED)
            .replace("NAMES", name)
    };
    check(
        &all(&[substitute(
            "Patient.name",
            r#"{"family":"x","given":["y","z"]}"#,
        )]),
        json,
        &names(r#"{"family":"x","given":["y","z"]},{"family":"x","given":["y","z"]}"#),
    );
    check(
        &all(&[substitute("Patient.name.family", r#""x""#)]),
        json,
        &names(r#"{"use":"official","family":"x","given":["B","C","D"]},{"text":"E"}"#),
    );
    check(
        &all(&[substitute("Patient.multipleBirth", "1")]),
        json,
        &r#"{"resourceType":"Patient",LABEL,"multipleBirthInteger":1,"name":[{"use":"official","family":"A","_family":{"id":"f"},"given":["B","C","D"]},{"text":"E"}]}"#
            .replace("LABEL", SUBSTITUTED),
    );
}

#[test]
fn substitute_keeps_what_an_earlier_rule_decided() {
    let keep = r#"{"path":"Patient.name.period.start","method":"keep"}"#.to_string();
    let given = r#"{"path":"Patient.name.given","method":"keep"}"#.to_string();
    let json = r#"{"resourceType":"Patient","name":[{"text":"A","given":["B"],"period":{"start":"2002","end":"2003"}}]}"#;
    for (rules, expected) in [
        (
            vec![keep.clone()],
            r#""given":["y","z"],"period":{"start":"2002"}"#,
        ),
        (vec![given.clone()], r#""given":["B","z"]"#),
        (
            vec![keep, given],
            r#""given":["B","z"],"period":{"start":"2002"}"#,
        ),
    ] {
        let rules = [
            rules,
            vec![substitute("Patient.name", r#"{"given":["y","z"]}"#)],
        ]
        .concat();
        check(
            &all(&rules),
            json,
            &format!(r#"{{"resourceType":"Patient",{SUBSTITUTED},"name":[{{{expected}}}]}}"#),
        );
    }
    // The reverse: the outer rule came first.
    check(
        &all(&[
            substitute("Patient.name", r#"{"family":"x"}"#),
            substitute("Patient.name.family", r#""y""#),
        ]),
        json,
        &format!(r#"{{"resourceType":"Patient",{SUBSTITUTED},"name":[{{"family":"x"}}]}}"#),
    );
}

#[test]
fn a_replacement_must_fit() {
    let json = r#"{"resourceType":"Patient","active":true,"text":{"status":"generated","div":"<div/>"},"name":[{"family":"A"}]}"#;
    for (path, with, error) in [
        ("Patient.active", r#""x""#, "INVALID_TYPE"),
        ("Patient.name", r#"{"colour":"x"}"#, "UNKNOWN_ELEMENT"),
        ("Patient.name", "null", "INVALID_TYPE"),
        // R4 allows no Narrative in `value[x]`, which is how its JSON is read.
        ("Patient.text", r#"{"status":"empty"}"#, "INVALID_CHOICE"),
    ] {
        let errors = run(&all(&[substitute(path, with)]), json).unwrap_err();
        assert_eq!(errors.len(), 1);
        let expected = format!("{path}: replaceWith doesn't fit a ");
        assert!(errors.concat().starts_with(&expected), "{errors:?}");
        assert!(errors.concat().contains(error), "{errors:?}");
    }
}

fn generalize(path: &str, settings: &str) -> String {
    format!(r#"{{"path":"{path}","method":"generalize",{settings}}}"#)
}

const TWENTIES: &str = r#""cases":{"$this>=0 and $this<20":"20","$this >= 20":"30"}"#;

#[test]
fn generalize_puts_an_integer_into_a_range() {
    let label = r#""meta":{"security":[{"code":"GENERALIZED","display":"exact value is replaced with a general value"}]}"#;
    let path = "Patient.telecom.rank";
    for (others, before, after) in [
        ("", 19, r#""rank":20"#),
        ("", 20, r#""rank":30"#),
        (r#","otherValues":"keep""#, 7, r#""rank":20"#),
    ] {
        check(
            &all(&[generalize(path, &format!("{TWENTIES}{others}"))]),
            &format!(r#"{{"resourceType":"Patient","telecom":[{{"id":"a","rank":{before}}}]}}"#),
            &format!(r#"{{"resourceType":"Patient",{label},"telecom":[{{"id":"a",{after}}}]}}"#),
        );
    }
    let json = r#"{"resourceType":"Patient","multipleBirthInteger":-1}"#;
    for (others, after) in [
        ("", ""),
        (r#","otherValues":"redact""#, ""),
        (r#","otherValues":"Keep""#, r#","multipleBirthInteger":-1"#),
    ] {
        check(
            &all(&[generalize(
                "Patient.multipleBirth",
                &format!("{TWENTIES}{others}"),
            )]),
            json,
            &format!(r#"{{"resourceType":"Patient",{label}{after}}}"#),
        );
    }
}

/// FHIRPath can't compare text with a number: https://hl7.org/fhirpath/N1/#comparison
#[test]
fn a_rule_that_cannot_do_its_work_is_an_error_or_leaves_nothing() {
    let path = "nodesByType('HumanName').family";
    let rules = |processing: &str| all(&[generalize(path, TWENTIES)]).replacen('{', processing, 1);
    let json = r#"{"resourceType":"Patient","id":"1","name":[{"family":"A"}]}"#;
    for processing in ["{", r#"{"processingErrors":"raise","#] {
        assert_eq!(
            run(&rules(processing), json).unwrap_err(),
            [format!(
                "{path}: generalize only works on integers, not on a string"
            )]
        );
    }
    let skip = rules(r#"{"processingErrors":"skip","#);
    check(&skip, json, r#"{"resourceType":"Patient",REDACTED}"#);
    let without_name = r#"{"resourceType":"Patient","id":"1"}"#;
    check(&skip, without_name, without_name);
    // Not a rule's fault.
    assert!(run(&skip, r#"{"resourceType":"Patient","active":1}"#).is_err());
}

#[test]
fn what_generalize_and_substitute_cannot_follow_is_an_error() {
    for (rule, error) in [
        (
            r#"{"path":"Patient","method":"substitute"}"#,
            ": no replaceWith",
        ),
        (r#"{"path":"Patient","method":"generalize"}"#, ": no cases"),
        (
            &generalize("Patient", r#""cases":[]"#),
            ": cases isn't an object",
        ),
        (
            &generalize("Patient", r#""cases":{"$this in ('a' | 'b')":"1"}"#),
            ": case $this in ('a' | 'b') isn't supported",
        ),
        (
            &generalize("Patient", r#""cases":{"$this>1 or $this<0":"1"}"#),
            ": case $this>1 or $this<0 isn't supported",
        ),
        (
            &generalize("Patient", r#""cases":{"$this>1":"$this+1"}"#),
            ": case $this>1 gives $this+1, which isn't an integer",
        ),
        (
            &generalize("Patient", r#""cases":{},"otherValues":"hide""#),
            ": otherValues isn't redact or keep",
        ),
        (
            r#"{"path":"Patient","method":"redact","cases":{}}"#,
            ": cases isn't supported",
        ),
    ] {
        assert_eq!(
            mistakes(&all(&[rule.into()])),
            [format!("fhirPathRules[0]{error}")]
        );
    }
    assert_eq!(
        mistakes(r#"{"fhirPathRules":[],"processingErrors":"ignore"}"#),
        ["processingErrors isn't raise or skip"]
    );
}
