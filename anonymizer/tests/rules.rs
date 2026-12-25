//! What each rule does to a small resource. `tests/anonymizer.cs` runs Microsoft's own tests.

#![allow(clippy::unwrap_used)]

use ironfly_anonymizer::Rules;
use same_json::same_json;

#[path = "../../tests/same_json/mod.rs"]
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
    let rules = |parameters: &str| {
        format!(
            r#"{{"fhirPathRules":[{{"path":"Patient","method":"dateShift"}}],"parameters":{{{parameters}}}}}"#
        )
    };
    for parameters in ["", r#""dateShiftKey":"""#] {
        assert_eq!(
            mistakes(&rules(parameters)),
            ["parameters: dateShift needs a dateShiftKey"]
        );
    }
}
