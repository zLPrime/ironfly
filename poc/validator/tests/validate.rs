//! What it reports besides rules, and how.

#![allow(clippy::unwrap_used)]

use ironfly_validator::{Answers, outcome, validate};

/// Such as `error INVALID_TYPE Patient.active (line 3, column 13): not a boolean`, without dom-6.
fn lines(json: &str) -> Vec<String> {
    let issues = validate(json, &Answers::default());
    let issues = issues.iter().filter(|issue| issue.id != "dom-6");
    issues.map(ToString::to_string).collect()
}

/// Each starts like this.
fn assert_starts(json: &str, expected: &[&str]) {
    let found = lines(json);
    let is_same =
        found.len() == expected.len() && found.iter().zip(expected).all(|(f, e)| f.starts_with(e));
    assert!(is_same, "expected {expected:#?}\ngot {found:#?}\nin {json}");
}

#[test]
fn what_cannot_be_read_is_all_it_reports() {
    assert_starts(
        "{\n  \"resourceType\": \"Patient\",\n  \"active\": tru }",
        &["fatal MALFORMED_JSON (line 3, column 16): "],
    );
    assert_starts("", &["fatal MALFORMED_JSON (line 1, column 0): "]);
    assert_starts("{}", &["error MISSING_RESOURCE_TYPE (line 1, column 1): "]);
    assert_starts(
        "{\n  \"resourceType\": \"Patient\",\n  \"active\": \"yes\",\n  \"nmae\": [],\n  \"contact\": [{ \"gender\": \"M\" }]\n}",
        &[
            "error INVALID_TYPE Patient.active (line 3, column 13): not a boolean",
            "error UNKNOWN_ELEMENT Patient.nmae (line 4, column 11): ",
        ],
    );
}

#[test]
fn an_issue_is_at_its_value() {
    // In the order of the JSON, whoever finds it.
    let json = r#"{
  "resourceType": "Bundle",
  "type": "collection",
  "entry": [
    { "resource": { "resourceType": "Patient",
      "gender": "M",
      "name": [{ "given": ["é", null], "_given": [null, {
        "extension": [{ "url": "http://example.org/x", "valuePeriod": { "start": "2012", "end": "2011" } }] }] }] } },
    { "resource": { "resourceType": "Observation", "status": "final",
      "code": { "text": "a" }, "valueQuantity": { "code": "kg" } } },
    { "resource": { "resourceType": "Observation", "code": { "text": "a" } } }
  ]
}"#;
    assert_starts(
        json,
        &[
            "error INVALID_CODE Bundle.entry[0].resource.gender (line 6, column 17): ",
            "error per-1 Bundle.entry[0].resource.name[0].given[1].extension[0].value[x] (line 8, column 71): ",
            "error qty-3 Bundle.entry[1].resource.value[x] (line 10, column 49): ",
            // Missing, so at what lacks it.
            "error MISSING_ELEMENT Bundle.entry[2].resource.status (line 11, column 19): ",
        ],
    );
}

/// `status` isn't `statusHistory`, but `value[x]` is `valueQuantity`.
#[test]
fn an_issue_is_not_at_a_longer_name() {
    let encounter = r#"{ "resourceType": "Encounter",
  "statusHistory": [{ "status": "planned", "period": { "start": "2012" } }],
  "status": "nonsense",
  "classHistory": [{ "class": { "code": "AMB" }, "period": { "start": "2012" } }]
}"#;
    let types = r#"{ "resourceType": "Encounter",
  "statusHistory": [{ "status": "planned", "period": { "start": "2012" } }],
  "status": 5,
  "class": 5,
  "classHistory": [{ "class": { "code": "AMB" }, "period": { "start": "2012" } }]
}"#;
    let amount = r#"{ "resourceType": "SubstanceReferenceInformation", "target": [{
  "amountType": { "text": "a" },
  "amountQuantity": { "code": "kg" },
  "organismType": { "text": "a" } }]
}"#;
    let effective = |first: &str, last: &str| {
        format!(
            r#"{{ "resourceType": "ResearchElementDefinition", "status": "draft", "type": "population",
  "characteristic": [{{ "definitionCanonical": "http://example.org/a",
  {first},
  "studyEffectivePeriod": {{ "start": "2012", "end": "2011" }},
  {last} }}]
}}"#
        )
    };
    let description = r#""studyEffectiveDescription": "a""#;
    let measure = r#""studyEffectiveGroupMeasure": "mean""#;
    let start = r#""studyEffectiveTimeFromStart": { "value": 1, "code": "d", "system": "http://unitsofmeasure.org" }"#;
    let choices = |fields: &str| {
        format!(
            r#"{{ "resourceType": "Observation", "status": "final", "code": {{ "text": "a" }}, {fields} }}"#
        )
    };
    // The fields are in a random order each time.
    for _ in 0..20 {
        assert_starts(
            encounter,
            &[
                // Missing, so not at `classHistory`.
                "error MISSING_ELEMENT Encounter.class (line 1, column 1): ",
                "error INVALID_CODE Encounter.status (line 3, column 13): ",
            ],
        );
        assert_starts(
            types,
            &[
                "error INVALID_TYPE Encounter.status (line 3, column 13): ",
                "error INVALID_TYPE Encounter.class (line 4, column 12): ",
            ],
        );
        assert_starts(
            amount,
            &[
                "error qty-3 SubstanceReferenceInformation.target[0].amount[x] (line 3, column 21): ",
            ],
        );
        for (first, last) in [
            (description, start),
            (start, measure),
            (measure, description),
        ] {
            assert_starts(
                &effective(first, last),
                &[
                    "error per-1 ResearchElementDefinition.characteristic[0].studyEffective[x] (line 4, column 27): ",
                ],
            );
        }
        // At the second one, which is the error.
        assert_starts(
            &choices("\n\"valueInteger\": 1,\n\"valueString\": \"a\""),
            &["error MULTIPLE_CHOICES Observation.value[x] (line 3, column 16): "],
        );
        // Not a type of a choice, or no type, or only metadata.
        for (field, column) in [
            (r#""valueText": "a""#, 14),
            (r#""value": "a""#, 10),
            (r#""value[x]": "a""#, 13),
        ] {
            let expected =
                format!("error INVALID_CHOICE Observation.value[x] (line 2, column {column}): ");
            assert_starts(&choices(&format!("\n{field}")), &[&expected]);
        }
        assert_starts(
            &choices("\n\"_valueString\": 5"),
            &["error INVALID_TYPE Observation.value[x] (line 2, column 17): "],
        );
    }
}

/// "Contained resources do not have narrative": <https://hl7.org/fhir/R4/domainresource-definitions.html#DomainResource.text>
#[test]
fn a_contained_resource_needs_no_narrative() {
    let json = r##"{"resourceType":"Bundle","type":"collection","entry":[{"resource":{"resourceType":"Patient",
        "contained":[{"resourceType":"Organization","id":"o1","name":"A"}],"managingOrganization":{"reference":"#o1"}}}]}"##;
    let issues = validate(json, &Answers::default());
    let missing = issues.iter().filter(|issue| issue.id == "dom-6");
    let paths: Vec<_> = missing.map(|issue| issue.path.as_str()).collect();
    assert_eq!(paths, ["Bundle.entry[0].resource"]);
}

#[test]
fn references_are_followed() {
    let observation = |rest: &str| {
        format!(r#"{{"resourceType":"Observation","status":"final","code":{{"text":"a"}},{rest}}}"#)
    };
    let medication = r#""contained":[{"resourceType":"Medication","id":"m1"}],"subject""#;
    for (rest, expected) in [
        (format!(r##"{medication}:{{"reference":"#m1"}}"##), true),
        // The type is allowed, but wrong.
        (format!(r##"{medication}:{{"reference":"#m1","type":"Patient"}}"##), true),
        (format!(r##"{medication}:{{"identifier":{{"value":"m1"}}}},"note":[{{"text":"a","authorReference":{{"reference":"#"}}}}],"partOf":[{{"reference":"#m1"}}]"##), true),
        (r##""contained":[{"resourceType":"Patient","id":"m1"}],"subject":{"reference":"#m1","type":"Patient"}"##.into(), false),
    ] {
        let found = lines(&observation(&rest));
        let wrong = found.iter().any(|l| l.starts_with("error INVALID_REFERENCE Observation."));
        assert_eq!(wrong, expected, "{rest}: {found:#?}");
    }

    let bundle = |url: &str, reference: &str| {
        let observation = observation(&format!(r#""subject":{{"reference":"{reference}"}}"#));
        format!(
            r#"{{"resourceType":"Bundle","type":"collection","entry":[{{"fullUrl":"http://example.org/o","resource":{observation}}},{{"fullUrl":"{url}","resource":{{"resourceType":"Medication"}}}}]}}"#
        )
    };
    let uuid = "urn:uuid:c757873d-ec9a-4326-a141-556f43239520";
    let expected = "error INVALID_REFERENCE Bundle.entry[0].resource.subject (line 1, column ";
    assert_starts(&bundle(uuid, uuid), &[expected]);
    assert_starts(
        &bundle("http://example.org/x", "http://example.org/x"),
        &[expected],
    );
    // It may be elsewhere.
    assert_starts(&bundle(uuid, "http://example.org/x"), &[]);
}

#[test]
fn codes_nobody_could_check_are_named() {
    let json = r#"{"resourceType":"Observation","status":"final","code":{"coding":[{"system":"http://loinc.org","code":"1"},{"system":"http://loinc.org","code":"2"},{"system":"http://example.org","code":"3"}]}}"#;
    let expected = [
        "information UNCHECKED_CODES Observation (line 1, column 1): 1 code of http://example.org",
        "information UNCHECKED_CODES Observation (line 1, column 1): 2 codes of http://loinc.org",
    ];
    assert_starts(json, &expected);
}

#[test]
fn the_outcome_is_valid_r4() {
    let json = "{\n  \"resourceType\": \"Patient\", \"active\": \"yes\" }";
    let outcome = outcome(&validate(json, &Answers::default()));
    let resource = ironfly::parse(&outcome).unwrap();
    resource.validate().unwrap();
    assert_eq!(
        outcome,
        r#"{"resourceType":"OperationOutcome","issue":[{"extension":[{"url":"http://hl7.org/fhir/StructureDefinition/operationoutcome-issue-line","valueInteger":2},{"url":"http://hl7.org/fhir/StructureDefinition/operationoutcome-issue-col","valueInteger":40},{"url":"http://hl7.org/fhir/StructureDefinition/operationoutcome-message-id","valueCode":"INVALID_TYPE"}],"severity":"error","code":"structure","details":{"text":"not a boolean"},"expression":["Patient.active"]}]}"#
    );
    // `value[x]` isn't FHIRPath, and an empty text isn't valid.
    let json = r#"{"resourceType":"Observation","valueQuantity":{"code":"kg"}}"#;
    let text = ironfly_validator::outcome(&validate(json, &Answers::default()));
    assert!(
        text.contains(r#""expression":["Observation.value"]"#),
        "{text}"
    );
    for json in ["", "{}", "[]", r#"{"resourceType":"Patient"}"#] {
        let text = ironfly_validator::outcome(&validate(json, &Answers::default()));
        ironfly::parse(&text).unwrap().validate().unwrap();
    }
}
