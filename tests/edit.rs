//! Creates and edits resources the way a server would, with the public API only.

#![allow(clippy::unwrap_used)]

use ironfly::{Error, Input, Object, Resource};

/// Such as `INVALID_TYPE Patient.active`.
fn errors<T>(result: Result<T, Vec<Error>>) -> Vec<String> {
    let errors = result.err().unwrap_or_default().into_iter();
    errors
        .map(|e| format!("{} {}", e.category, e.path))
        .collect()
}

#[test]
fn a_new_resource_has_only_a_type() {
    let patient = Resource::new("Patient").unwrap();
    assert_eq!(patient.to_json(), r#"{"resourceType":"Patient"}"#);
}

#[test]
fn a_new_resource_needs_a_type_of_r4() {
    for name in ["Patients", "HumanName", "DomainResource", ""] {
        let expected = format!("UNSUPPORTED_RESOURCE {name}");
        assert_eq!(errors(Resource::new(name)), [expected]);
    }
}

#[test]
fn a_patient_is_built_from_code() {
    let mut patient = Resource::new("Patient").unwrap();
    let name = Object::new()
        .with("family", "Chalmers")
        .with("given", ["Peter", "James"]);
    patient.set("active", true).unwrap();
    patient.set("birthDate", "1974-12-25").unwrap();
    patient.set("multipleBirthInteger", 2).unwrap();
    patient.set("name", [name]).unwrap();

    let expected = r#"{"resourceType":"Patient","active":true,"birthDate":"1974-12-25","multipleBirthInteger":2,"name":[{"family":"Chalmers","given":["Peter","James"]}]}"#;
    assert_eq!(patient.to_json(), expected);
    assert_eq!(patient.get("birthDate").unwrap().type_name(), "date");
}

#[test]
fn a_bundle_holds_other_resources() {
    let mut patient = Resource::new("Patient").unwrap();
    patient.set("id", "p1").unwrap();
    let mut bundle = Resource::new("Bundle").unwrap();
    bundle.set("type", "collection").unwrap();
    let entry = Object::new().with("resource", patient.clone());
    bundle.set("entry", vec![entry]).unwrap();

    let expected = r#"{"resourceType":"Bundle","type":"collection","entry":[{"resource":{"resourceType":"Patient","id":"p1"}}]}"#;
    assert_eq!(bundle.to_json(), expected);
    let nested = bundle.get("entry").unwrap().get("resource").unwrap();
    assert_eq!(nested.type_name(), "Patient");
}

/// Text works for each primitive, as `Element::text` returns it.
#[test]
fn text_is_kept_exactly() {
    let mut observation = Resource::new("Observation").unwrap();
    let quantity = Object::new().with("value", "75.50").with("unit", "kg");
    observation.set("valueQuantity", quantity).unwrap();
    let value = observation.get("value[x]").unwrap().get("value").unwrap();
    assert_eq!(value.text().unwrap(), "75.50");
    assert!(observation.to_json().contains(r#""value":75.50"#));

    observation.set("valueBoolean", "true").unwrap();
    assert!(observation.to_json().contains(r#""valueBoolean":true"#));
    observation.set("valueInteger", "-5").unwrap();
    assert!(observation.to_json().contains(r#""valueInteger":-5"#));
    let text = "Caf\u{e9} \"Ole\"\n\\ true";
    observation.set("valueString", text).unwrap();
    assert_eq!(observation.get("value[x]").unwrap().text().unwrap(), text);
}

#[test]
fn a_whole_number_fits_a_decimal() {
    let mut observation = Resource::new("Observation").unwrap();
    let quantity = Object::new().with("value", 75);
    observation.set("valueQuantity", quantity).unwrap();
    assert!(observation.to_json().contains(r#""value":75}"#));
}

#[test]
fn set_replaces_a_value_or_a_choice_of_another_type() {
    let mut patient = Resource::new("Patient").unwrap();
    patient.set("gender", "male").unwrap();
    patient.set("deceasedBoolean", true).unwrap();
    patient.set("gender", "female").unwrap();
    patient.set("deceasedDateTime", "2015-02").unwrap();

    let expected = r#"{"resourceType":"Patient","gender":"female","deceasedDateTime":"2015-02"}"#;
    assert_eq!(patient.to_json(), expected);
}

#[test]
fn a_new_value_is_checked_like_json() {
    let object = Object::new;
    let mut patient = Resource::new("Patient").unwrap();
    patient.set("birthDate", "1974-12-25").unwrap();
    let before = patient.to_json();
    let mut check = |name: &str, value: Input, expected: &[&str]| {
        assert_eq!(errors(patient.set(name, value)), expected, "{name}");
        assert_eq!(patient.to_json(), before);
    };

    check(
        "birthDate",
        "yesterday".into(),
        &["INVALID_PRIMITIVE Patient.birthDate"],
    );
    check(
        "birthDate",
        "".into(),
        &["INVALID_PRIMITIVE Patient.birthDate"],
    );
    check(
        "birthDate",
        1974.into(),
        &["INVALID_TYPE Patient.birthDate"],
    );
    check(
        "active",
        "yes".into(),
        &["INVALID_PRIMITIVE Patient.active"],
    );
    check(
        "active",
        " true".into(),
        &["INVALID_PRIMITIVE Patient.active"],
    );
    check("active", 1.into(), &["INVALID_TYPE Patient.active"]);
    check("gender", true.into(), &["INVALID_TYPE Patient.gender"]);
    check(
        "favouriteColour",
        "red".into(),
        &["UNKNOWN_ELEMENT Patient.favouriteColour"],
    );
    check(
        "_birthDate",
        "1974".into(),
        &["UNKNOWN_ELEMENT Patient._birthDate"],
    );
    check(
        "resourceType",
        "Patient".into(),
        &["UNKNOWN_ELEMENT Patient.resourceType"],
    );
    check("", "red".into(), &["UNKNOWN_ELEMENT Patient."]);
    check(
        "deceasedString",
        "no".into(),
        &["INVALID_CHOICE Patient.deceased[x]"],
    );
    check(
        "deceased[x]",
        true.into(),
        &["INVALID_CHOICE Patient.deceased[x]"],
    );
    // How many
    check(
        "birthDate",
        ["1974"].into(),
        &["INVALID_CARDINALITY Patient.birthDate"],
    );
    check(
        "name",
        object().with("family", "A").into(),
        &["INVALID_CARDINALITY Patient.name"],
    );
    check(
        "name",
        Vec::<Object>::new().into(),
        &["INVALID_CARDINALITY Patient.name"],
    );
    check("name", [["A"]].into(), &["INVALID_TYPE Patient.name[0]"]);
    // Complex types and resources
    check("name", ["Peter"].into(), &["INVALID_TYPE Patient.name[0]"]);
    check(
        "name",
        [object()].into(),
        &["EMPTY_ELEMENT Patient.name[0]"],
    );
    check(
        "maritalStatus",
        Resource::new("Patient").unwrap().into(),
        &["INVALID_TYPE Patient.maritalStatus"],
    );
    check(
        "contained",
        [object().with("id", "a")].into(),
        &["MISSING_RESOURCE_TYPE Patient.contained[0]"],
    );
    // Every error at once
    let name = object()
        .with("family", 5)
        .with("colour", "red")
        .with("given", ["A", ""])
        .with("family", "B");
    check(
        "name",
        [name].into(),
        &[
            "INVALID_TYPE Patient.name[0].family",
            "UNKNOWN_ELEMENT Patient.name[0].colour",
            "INVALID_PRIMITIVE Patient.name[0].given[1]",
            "MALFORMED_JSON Patient.name[0].family",
        ],
    );
}

#[test]
fn a_new_extension_is_checked_like_json() {
    let url = "http://example.org/pet";
    let mut patient = Resource::new("Patient").unwrap();
    let mut check = |extension: Object, expected: &[&str]| {
        assert_eq!(errors(patient.set("extension", [extension])), expected);
    };
    let simple = |url: &str| Object::new().with("url", url).with("valueString", "cat");

    check(simple(url), &[]);
    check(
        Object::new()
            .with("url", url)
            .with("extension", [simple("name")]),
        &[],
    );
    let invalid = ["INVALID_EXTENSION Patient.extension[0]"];
    check(simple("name"), &invalid);
    check(simple("urn:oid:1.2"), &invalid);
    check(Object::new().with("url", url), &invalid);
    check(Object::new().with("valueString", "cat"), &invalid);
    check(simple(url).with("extension", [simple("name")]), &invalid);
    check(
        simple(url).with("valueCode", "cat"),
        &["MULTIPLE_CHOICES Patient.extension[0].value[x]"],
    );
    check(
        simple("a b"),
        &["INVALID_PRIMITIVE Patient.extension[0].url"],
    );
}

/// Of a primitive, an `Object` sets the metadata and text the value.
#[test]
fn a_primitive_keeps_what_isnt_set() {
    let extension = || {
        Object::new()
            .with("url", "http://example.org/pet")
            .with("valueCode", "x")
    };
    let mut patient = Resource::new("Patient").unwrap();
    let metadata = Object::new().with("extension", [extension()]);
    patient.set("birthDate", metadata).unwrap();
    let only_metadata = r#"{"resourceType":"Patient","_birthDate":{"extension":[{"url":"http://example.org/pet","valueCode":"x"}]}}"#;
    assert_eq!(patient.to_json(), only_metadata);

    patient.set("birthDate", "1974").unwrap();
    let both = only_metadata.replace("\"_birthDate", "\"birthDate\":\"1974\",\"_birthDate");
    assert_eq!(patient.to_json(), both);
    patient
        .set("birthDate", Object::new().with("id", "a"))
        .unwrap();
    let expected = r#"{"resourceType":"Patient","birthDate":"1974","_birthDate":{"id":"a"}}"#;
    assert_eq!(patient.to_json(), expected);

    let id = Object::new().with("id", "a");
    assert_eq!(errors(patient.set("id", id)), ["INVALID_TYPE Patient.id"]);
}

/// JSON fills the gaps with `null`.
#[test]
fn some_items_have_only_metadata() {
    let mut patient = Resource::new("Patient").unwrap();
    let given: [Input; 2] = ["Jim".into(), Object::new().with("id", "a").into()];
    patient
        .set("name", [Object::new().with("given", given)])
        .unwrap();

    let expected =
        r#"{"resourceType":"Patient","name":[{"given":["Jim",null],"_given":[null,{"id":"a"}]}]}"#;
    assert_eq!(patient.to_json(), expected);
    assert!(ironfly::parse(expected).is_ok());
}

/// 100 levels, as for `parse`.
#[test]
fn nesting_is_limited() {
    let nested = |extensions: usize| {
        let mut extension = Object::new()
            .with("url", "http://example.org/a")
            .with("valueCode", "x");
        for _ in 1..extensions {
            extension = Object::new()
                .with("url", "http://example.org/a")
                .with("extension", [extension]);
        }
        extension
    };
    let mut patient = Resource::new("Patient").unwrap();
    // The Patient, then an array and an object for each extension.
    patient.set("extension", [nested(49)]).unwrap();
    assert!(ironfly::parse(&patient.to_json()).is_ok());
    let too_deep = errors(patient.set("extension", [nested(50)]));
    assert_eq!(too_deep.len(), 1);
    assert!(
        too_deep
            .iter()
            .all(|e| e.starts_with("TOO_LARGE Patient.extension[0]"))
    );

    // As a nested resource, it would be two levels deeper. That fits only with one extension less.
    let mut other = Resource::new("Patient").unwrap();
    assert_eq!(
        errors(other.set("contained", [patient.clone()])),
        ["TOO_LARGE Patient.contained[0]"]
    );
    patient.set("extension", [nested(48)]).unwrap();
    other.set("contained", [patient]).unwrap();
    assert!(ironfly::parse(&other.to_json()).is_ok());
}

#[test]
fn items_can_be_added_replaced_and_removed() {
    let mut patient = Resource::new("Patient").unwrap();
    let name = |text: &str| Object::new().with("text", text);
    patient.add("name", name("A")).unwrap();
    patient.set("active", true).unwrap();
    patient.add("name", name("B")).unwrap();
    patient.set("name[0]", name("C")).unwrap();
    let expected = r#"{"resourceType":"Patient","name":[{"text":"C"},{"text":"B"}],"active":true}"#;
    assert_eq!(patient.to_json(), expected);

    let missing = "INVALID_CARDINALITY Patient.name";
    assert_eq!(errors(patient.set("name[2]", name("D"))), [missing]);
    assert_eq!(patient.to_json(), expected);
    assert!(!patient.remove("name[2]").unwrap());
    assert!(patient.remove("name[0]").unwrap());
    assert!(patient.remove("active").unwrap());
    assert_eq!(
        patient.to_json(),
        r#"{"resourceType":"Patient","name":[{"text":"B"}]}"#
    );
}
