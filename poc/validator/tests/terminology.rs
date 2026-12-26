//! Asks about codes R4 doesn't list, with answers recorded from tx.fhir.org on 2026-12-26, some shortened.

#![allow(clippy::indexing_slicing, clippy::unwrap_used)]

use ironfly::Question;
use ironfly_validator::{Answers, requests, validate};

/// An Observation with these codings.
fn observation(codings: &str) -> String {
    format!(r#"{{"resourceType":"Observation","status":"final","code":{{"coding":[{codings}]}}}}"#)
}

const WEIGHT: &str = r#"{"system":"http://loinc.org","code":"29463-7"}"#;
const WRONG: &str = r#"{"system":"http://loinc.org","version":"2.62","code":"29463-8"}"#;
const LOCAL: &str = r#"{"system":"http://example.org/x","code":"a"}"#;

const VALID: &str = r#"{"name":"validation","resource":{"resourceType":"Parameters","parameter":[{"name":"result","valueBoolean":true},{"name":"system","valueUri":"http://loinc.org"},{"name":"code","valueCode":"29463-7"},{"name":"version","valueString":"2.83"},{"name":"display","valueString":"Body weight"}]}}"#;
const INVALID: &str = r#"{"name":"validation","resource":{"resourceType":"Parameters","parameter":[{"name":"result","valueBoolean":false},{"name":"message","valueString":"Unknown code '29463-8' in the CodeSystem 'http://loinc.org' version '2.83'"},{"name":"issues","resource":{"resourceType":"OperationOutcome","issue":[{"severity":"error","code":"code-invalid","details":{"text":"Unknown code '29463-8' in the CodeSystem 'http://loinc.org' version '2.83'"}}]}}]}}"#;
const UNKNOWN_SYSTEM: &str = r#"{"name":"validation","resource":{"resourceType":"Parameters","parameter":[{"name":"result","valueBoolean":false},{"name":"message","valueString":"A definition for CodeSystem 'http://example.org/x' could not be found, so the code cannot be validated"},{"name":"x-caused-by-unknown-system","valueCanonical":"http://example.org/x"}]}}"#;
const UNKNOWN_VALUE_SET: &str = r#"{"name":"validation","resource":{"resourceType":"OperationOutcome","issue":[{"severity":"error","code":"not-found","details":{"text":"A definition for the value Set 'http://hl7.org/fhir/ValueSet/nope' could not be found"}}]}}"#;

fn response(answers: &[&str]) -> String {
    let answers = answers.join(",");
    format!(r#"{{"resourceType":"Parameters","parameter":[{answers}]}}"#)
}

/// The issues about codes, given what the server answers to the only request.
fn issues(json: &str, response: &str) -> Vec<String> {
    let mut answers = Answers::default();
    let requests = requests(&answers.questions([json])).unwrap();
    assert_eq!(requests.len(), 1);
    answers.read(&requests[0], response).unwrap();
    assert!(answers.questions([json]).is_empty());
    let issues = validate(json, &answers);
    let issues = issues.iter().filter(|issue| issue.id.contains("CODE"));
    issues.map(ToString::to_string).collect()
}

#[test]
fn each_question_is_asked_once_in_the_order_of_the_json() {
    let first = observation(&[LOCAL, WEIGHT, LOCAL].join(","));
    let second = observation(&[WEIGHT, WRONG].join(","));
    let questions = Answers::default().questions([&*first, "{", &second]);
    let codes: Vec<_> = questions.iter().map(|q| &*q.code).collect();
    assert_eq!(codes, ["a", "29463-7", "29463-8"]);
}

#[test]
fn a_request_has_the_parameters_of_validate_code() {
    let requests = |json: &str| requests(&Answers::default().questions([json])).unwrap();
    let found = requests(&observation(WRONG));
    assert_eq!(found[0].path, "CodeSystem/$batch-validate-code");
    assert_eq!(
        found[0].body,
        r#"{"resourceType":"Parameters","parameter":[{"name":"validation","resource":{"resourceType":"Parameters","parameter":[{"name":"url","valueUri":"http://loinc.org"},{"name":"code","valueCode":"29463-8"},{"name":"version","valueString":"2.62"}]}}]}"#
    );

    // Those about value sets go elsewhere.
    let json = r#"{"resourceType":"Patient","photo":[{"contentType":"png"}],"maritalStatus":{"coding":[{"system":"http://loinc.org","code":"1"}]}}"#;
    let found = requests(json);
    let paths: Vec<_> = found.iter().map(|request| request.path).collect();
    assert_eq!(
        paths,
        [
            "CodeSystem/$batch-validate-code",
            "ValueSet/$batch-validate-code"
        ]
    );
    assert_eq!(
        found[1].body,
        r#"{"resourceType":"Parameters","parameter":[{"name":"validation","resource":{"resourceType":"Parameters","parameter":[{"name":"url","valueUri":"http://hl7.org/fhir/ValueSet/mimetypes"},{"name":"code","valueCode":"png"},{"name":"system","valueUri":"urn:ietf:bcp:13"}]}}]}"#
    );
}

#[test]
fn a_request_has_at_most_100_questions() {
    let question = |code: String| Question {
        value_set: None,
        system: "http://loinc.org".into(),
        version: None,
        code,
    };
    let questions: Vec<_> = (0..250).map(|i| question(i.to_string())).collect();
    let requests = requests(&questions).unwrap();
    let counts = requests
        .iter()
        .map(|r| r.body.matches("validation").count());
    assert_eq!(counts.collect::<Vec<_>>(), [100, 100, 50]);
    // Not from a resource, which can't have an empty code.
    assert!(ironfly_validator::requests(&[question(String::new())]).is_err());
}

#[test]
fn the_answers_become_issues() {
    let json = observation(&[WEIGHT, WRONG, LOCAL].join(","));
    let found = issues(&json, &response(&[VALID, INVALID, UNKNOWN_SYSTEM]));
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(found[0].starts_with("error INVALID_CODE Observation.code.coding[1] (line 1, "));
    assert!(found[0].contains("Unknown code '29463-8' in the CodeSystem"));
    assert!(found[1].starts_with("warning UNCHECKED_CODE Observation.code.coding[2] (line 1, "));

    let json = r#"{"resourceType":"Patient","photo":[{"contentType":"png"}]}"#;
    let found = issues(json, &response(&[UNKNOWN_VALUE_SET]));
    assert!(found[0].starts_with("warning UNCHECKED_CODE Patient.photo[0].contentType "));
}

#[test]
fn a_failure_is_never_an_answer() {
    let json = observation(&[WEIGHT, WRONG].join(","));
    let mut answers = Answers::default();
    let questions = answers.questions([&json]);
    let request = &requests(&questions).unwrap()[0];
    let crash = r#"{"name":"validation","resource":{"resourceType":"OperationOutcome","issue":[{"severity":"fatal","code":"exception","details":{"text":"Out of memory"}}]}}"#;
    let empty = r#"{"name":"validation","resource":{"resourceType":"Parameters"}}"#;
    for (text, expected) in [
        ("<html>".into(), "MALFORMED_JSON"),
        (String::new(), "MALFORMED_JSON"),
        (response(&[VALID]), "1 answers to 2 questions"),
        (response(&[VALID; 3]), "3 answers to 2 questions"),
        (response(&[VALID, crash]), "Out of memory"),
        (response(&[VALID, empty]), "29463-8"),
        (
            response(&[VALID, r#"{"name":"validation"}"#]),
            "29463-8",
        ),
        (
            r#"{"resourceType":"OperationOutcome","issue":[{"severity":"error","code":"exception"}]}"#.into(),
            "0 answers to 2 questions",
        ),
    ] {
        let error = answers.read(request, &text).unwrap_err();
        assert!(error.contains(expected), "{text}: {error}");
        // Not even those before the failure count.
        assert_eq!(answers.questions([&json]), questions);
    }
}
