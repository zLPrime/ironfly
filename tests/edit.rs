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

const BIRTH_TIME: &str = "http://hl7.org/fhir/StructureDefinition/patient-birthTime";
const DATA_ABSENT_REASON: &str = "http://hl7.org/fhir/StructureDefinition/data-absent-reason";

#[test]
fn a_new_resource_has_only_a_type() {
    let patient = Resource::new("Patient").unwrap();
    assert_eq!(patient.to_json(), r#"{"resourceType":"Patient"}"#);
}

#[test]
fn a_new_resource_needs_a_type_of_r4() {
    for name in ["Patients", "HumanName", "DomainResource", ""] {
        let expected = format!("UNKNOWN_RESOURCE {name}");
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
fn a_resource_is_built_from_an_object() {
    let name = Object::new().with("given", ["Peter", "James"]);
    let object = Object::new().with("active", true).with("name", [name]);
    let patient = Resource::from_object("Patient", object).unwrap();
    let expected =
        r#"{"resourceType":"Patient","active":true,"name":[{"given":["Peter","James"]}]}"#;
    assert_eq!(patient.to_json(), expected);
    // Unlike an element, it may be empty.
    let empty = Resource::from_object("Patient", Object::new()).unwrap();
    assert_eq!(empty.to_json(), r#"{"resourceType":"Patient"}"#);

    // Every error at once, but none of the elements of an unknown type.
    let wrong = Object::new()
        .with("birthDate", "yesterday")
        .with("active", true)
        .with("name", [Object::new()])
        .with("active", false)
        .with("deceasedBoolean", true)
        .with("deceasedDateTime", "2015");
    assert_eq!(
        errors(Resource::from_object("Patient", wrong.clone())),
        [
            "INVALID_PRIMITIVE Patient.birthDate",
            "EMPTY_ELEMENT Patient.name[0]",
            "DUPLICATE_KEY Patient.active",
            "MULTIPLE_CHOICES Patient.deceased[x]",
        ]
    );
    assert_eq!(
        errors(Resource::from_object("HumanName", wrong)),
        ["UNKNOWN_RESOURCE HumanName"]
    );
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
        &["EMPTY_ELEMENT Patient.name"],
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
    check(
        "contained",
        ["a"].into(),
        &["INVALID_TYPE Patient.contained[0]"],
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
            "DUPLICATE_KEY Patient.name[0].family",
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
    let from_object = |extension: Object| {
        let object = Object::new().with("extension", [extension]);
        Resource::from_object("Patient", object)
    };
    assert!(from_object(nested(49)).is_ok());
    assert_eq!(errors(from_object(nested(50))).len(), 1);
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

const PATIENT: &str = r#"{"resourceType":"Patient","name":[{"family":"Chalmers","given":["Peter","James"]},{"text":"Jim"}],"birthDate":"1974-12-25"}"#;

fn patient() -> Resource {
    ironfly::parse(PATIENT).unwrap()
}

/// `PATIENT` with one part replaced.
fn patient_with(old: &str, new: &str) -> String {
    assert_eq!(PATIENT.matches(old).count(), 1);
    PATIENT.replace(old, new)
}

#[test]
fn a_path_leads_to_an_item() {
    let mut patient = patient();
    patient.set("name[0].given[1]", "Jim").unwrap();
    assert_eq!(patient.to_json(), patient_with("James", "Jim"));

    patient
        .set("name[0]", Object::new().with("text", "P"))
        .unwrap();
    let expected = patient_with(
        r#""family":"Chalmers","given":["Peter","James"]"#,
        r#""text":"P""#,
    );
    assert_eq!(patient.to_json(), expected);
}

#[test]
fn a_path_creates_missing_parents() {
    let mut patient = Resource::new("Patient").unwrap();
    patient
        .set("meta.lastUpdated", "2026-12-22T09:30:10Z")
        .unwrap();
    patient.add("meta.profile", "http://example.org/p").unwrap();
    patient
        .add("maritalStatus.coding", Object::new().with("code", "M"))
        .unwrap();
    let expected = r#"{"resourceType":"Patient","meta":{"lastUpdated":"2026-12-22T09:30:10Z","profile":["http://example.org/p"]},"maritalStatus":{"coding":[{"code":"M"}]}}"#;
    assert_eq!(patient.to_json(), expected);
}

/// Each lands beside the items that are there, even if other elements follow.
#[test]
fn add_appends_an_item() {
    let mut patient = patient();
    patient.add("name[0].given", "Tom").unwrap();
    patient
        .add("name", Object::new().with("text", "T"))
        .unwrap();
    let expected = patient_with(r#""James"]"#, r#""James","Tom"]"#)
        .replace(r#"{"text":"Jim"}"#, r#"{"text":"Jim"},{"text":"T"}"#);
    assert_eq!(patient.to_json(), expected);
}

#[test]
fn remove_tells_whether_it_was_there() {
    let mut patient = patient();
    assert!(patient.remove("name[0].given[0]").unwrap());
    assert_eq!(patient.to_json(), patient_with(r#""Peter","#, ""));
    assert!(patient.remove("name[0].given").unwrap());
    assert!(patient.remove("name[1]").unwrap());
    assert!(patient.remove("birthDate").unwrap());
    let expected = r#"{"resourceType":"Patient","name":[{"family":"Chalmers"}]}"#;
    assert_eq!(patient.to_json(), expected);

    for missing in [
        "birthDate",
        "name[1]",
        "name[0].given[0]",
        "name[7].text",
        "meta.tag",
        "photo",
        "deceasedBoolean",
    ] {
        assert!(!patient.remove(missing).unwrap(), "{missing}");
    }
    assert_eq!(patient.to_json(), expected);
    assert!(patient.remove("name").unwrap());
    assert_eq!(patient.to_json(), r#"{"resourceType":"Patient"}"#);
}

/// Such as to hide a value, and say why with an extension.
#[test]
fn remove_value_keeps_the_metadata() {
    let json = r#"{"resourceType":"Patient","name":[{"family":"A","_family":{"id":"a"},"given":["B","C"],"_given":[null,{"id":"c"}]}]}"#;
    let mut patient = ironfly::parse(json).unwrap();
    for (path, left) in [
        (
            "name[0].given[1]",
            r#""given":["B",null],"_given":[null,{"id":"c"}]"#,
        ),
        ("name[0].given[0]", r#""_given":[{"id":"c"}]"#),
        ("name[0].given[0]", r#""_given":[{"id":"c"}]"#),
        ("birthDate", r#""_given":[{"id":"c"}]"#),
    ] {
        let is_there = patient.remove_value(path).unwrap();
        assert_eq!(is_there, path != "birthDate");
        let expected =
            r#"{"resourceType":"Patient","name":[{"family":"A","_family":{"id":"a"},LEFT}]}"#;
        assert_eq!(patient.to_json(), expected.replace("LEFT", left));
    }
    // Without metadata, or if it isn't a primitive, it is the same as `remove`.
    let mut patient =
        ironfly::parse(r#"{"resourceType":"Patient","name":[{"text":"A"}]}"#).unwrap();
    assert_eq!(
        errors(patient.remove_value("name[0].text")),
        ["EMPTY_ELEMENT Patient.name[0]"]
    );
    assert!(patient.remove_value("name[0]").unwrap());
    assert_eq!(patient.to_json(), r#"{"resourceType":"Patient"}"#);
}

#[test]
fn a_path_enters_a_nested_resource() {
    let mut bundle = Resource::new("Bundle").unwrap();
    bundle
        .add("entry", Object::new().with("resource", patient()))
        .unwrap();
    bundle.set("entry[0].resource.birthDate", "1980").unwrap();
    let nested = bundle
        .get("entry")
        .unwrap()
        .get("resource")
        .unwrap()
        .resource()
        .unwrap();
    assert_eq!(nested.to_json(), patient_with("1974-12-25", "1980"));
    assert_eq!(
        errors(bundle.set("entry[0].resource.status", "x")),
        ["UNKNOWN_ELEMENT Bundle.entry[0].resource.status"]
    );
    // A resource may be empty, unlike an element.
    for path in ["name", "birthDate"] {
        assert!(bundle.remove(&format!("entry[0].resource.{path}")).unwrap());
    }

    bundle
        .add(
            "entry",
            Object::new().with("fullUrl", "http://example.org/1"),
        )
        .unwrap();
    assert_eq!(
        errors(bundle.set("entry[1].resource.birthDate", "1980")),
        ["INVALID_PATH Bundle.entry[1].resource"]
    );
    assert!(!bundle.remove("entry[1].resource.birthDate").unwrap());
}

#[test]
fn a_path_finds_a_choice_by_either_name() {
    let mut observation = Resource::new("Observation").unwrap();
    observation.set("valueQuantity.value", "75.50").unwrap();
    observation.set("value[x].unit", "kg").unwrap();
    let expected = r#"{"resourceType":"Observation","valueQuantity":{"value":75.50,"unit":"kg"}}"#;
    assert_eq!(observation.to_json(), expected);

    // Of another type, it can only be replaced as a whole.
    let result = observation.set("valuePeriod.start", "2015");
    assert_eq!(errors(result), ["MULTIPLE_CHOICES Observation.value[x]"]);
    assert!(!observation.remove("valueString").unwrap());
    assert!(!observation.remove("valuePeriod.start").unwrap());
    assert_eq!(observation.to_json(), expected);
    assert!(observation.remove("value[x]").unwrap());
    assert!(!observation.remove("value[x]").unwrap());
}

#[test]
fn a_path_reaches_the_metadata_of_a_primitive() {
    let birth_time = |time: &str| {
        Object::new()
            .with("url", BIRTH_TIME)
            .with("valueDateTime", time)
    };
    let mut patient = patient();
    patient
        .add(
            "birthDate.extension",
            birth_time("1974-12-25T14:35:45-05:00"),
        )
        .unwrap();
    patient.set("birthDate", "1974-12-26").unwrap();
    patient
        .set(
            "birthDate.extension[0].valueDateTime",
            "1974-12-26T01:00:00Z",
        )
        .unwrap();
    let birth_date = patient.get("birthDate").unwrap();
    assert_eq!(birth_date.text().unwrap(), "1974-12-26");
    let time = birth_date
        .extension(BIRTH_TIME)
        .unwrap()
        .get("value[x]")
        .unwrap();
    assert_eq!(time.text().unwrap(), "1974-12-26T01:00:00Z");

    // Without its value it needs the metadata, with it not.
    assert!(patient.remove("birthDate.extension").unwrap());
    assert_eq!(patient.to_json(), patient_with("1974-12-25", "1974-12-26"));
    patient.remove("birthDate").unwrap();
    patient.set("birthDate.id", "a").unwrap();
    assert_eq!(
        errors(patient.remove("birthDate.id")),
        ["EMPTY_ELEMENT Patient.birthDate"]
    );

    assert_eq!(
        errors(patient.set("id.extension", ["a"])),
        ["UNKNOWN_ELEMENT Patient.id.extension"]
    );
    assert_eq!(
        errors(patient.set("birthDate.extnsion", ["a"])),
        ["UNKNOWN_ELEMENT Patient.birthDate.extnsion"]
    );
}

/// The JSON has `null` only while some item needs it.
#[test]
fn gaps_come_and_go_with_metadata() {
    let masked = Object::new()
        .with("url", DATA_ABSENT_REASON)
        .with("valueCode", "masked");
    let mut patient = patient();
    patient
        .add("name[0].given[1].extension", masked.clone())
        .unwrap();
    let extension = r#"{"extension":[{"url":"http://hl7.org/fhir/StructureDefinition/data-absent-reason","valueCode":"masked"}]}"#;
    let expected = patient_with(
        r#""James"]"#,
        &format!(r#""James"],"_given":[null,{extension}]"#),
    );
    assert_eq!(patient.to_json(), expected);
    // As parsed, the gap is a null of its own.
    let mut parsed = ironfly::parse(&expected).unwrap();
    parsed.add("name[0].given[0].extension", masked).unwrap();
    let both = expected.replace("[null,", &format!("[{extension},"));
    assert_eq!(parsed.to_json(), both);

    let mut parsed = ironfly::parse(&expected).unwrap();
    assert!(parsed.remove("name[0].given[1].extension").unwrap());
    assert_eq!(parsed.to_json(), PATIENT);
    let mut parsed = ironfly::parse(&expected).unwrap();
    assert!(parsed.remove("name[0].given[1]").unwrap());
    assert_eq!(parsed.to_json(), patient_with(r#","James""#, ""));
}

#[test]
fn an_edit_with_an_error_changes_nothing() {
    let mut patient = patient();
    patient
        .add(
            "extension",
            Object::new()
                .with("url", "http://example.org/a")
                .with("valueCode", "x"),
        )
        .unwrap();
    let before = patient.to_json();
    let text = || Object::new().with("text", "A");

    let results = [
        (patient.set("name[2]", text()), "INVALID_PATH Patient.name"),
        (
            patient.set("name[2].text", "A"),
            "INVALID_PATH Patient.name",
        ),
        (patient.set("name.text", "A"), "INVALID_PATH Patient.name"),
        (
            patient.set("photo[0].title", "A"),
            "INVALID_PATH Patient.photo",
        ),
        (
            patient.set("birthDate[0]", "1974"),
            "INVALID_PATH Patient.birthDate",
        ),
        (
            patient.set("maritalStatus[0].text", "A"),
            "INVALID_PATH Patient.maritalStatus",
        ),
        (
            patient.add("birthDate", "1974"),
            "INVALID_PATH Patient.birthDate",
        ),
        (patient.add("name[0]", text()), "INVALID_PATH Patient.name"),
        (
            patient.add("name", Object::new()),
            "EMPTY_ELEMENT Patient.name[2]",
        ),
        (
            patient.set("meta.lastUpdated", "today"),
            "INVALID_PRIMITIVE Patient.meta.lastUpdated",
        ),
        (
            patient.remove("name[1].text").map(drop),
            "EMPTY_ELEMENT Patient.name[1]",
        ),
        (
            patient.remove("name[1].colour").map(drop),
            "UNKNOWN_ELEMENT Patient.name[1].colour",
        ),
        (
            patient.remove("meta.colour").map(drop),
            "UNKNOWN_ELEMENT Patient.meta.colour",
        ),
        (
            patient.remove("birthDate[0]").map(drop),
            "INVALID_PATH Patient.birthDate",
        ),
        (
            patient.remove("extension[0].url").map(drop),
            "INVALID_EXTENSION Patient.extension[0]",
        ),
        (
            patient.remove("extension[0].value[x]").map(drop),
            "INVALID_EXTENSION Patient.extension[0]",
        ),
        (
            patient.set("extension[0].url", "a"),
            "INVALID_EXTENSION Patient.extension[0]",
        ),
        (
            patient.set("extension[0].valueString", ""),
            "INVALID_PRIMITIVE Patient.extension[0].value[x]",
        ),
        (patient.set("name[0", "a"), "UNKNOWN_ELEMENT Patient.name[0"),
        (
            patient.set("name[+1]", "a"),
            "UNKNOWN_ELEMENT Patient.name[+1]",
        ),
        (
            patient.set("name[0]..text", "a"),
            "UNKNOWN_ELEMENT Patient.name[0].",
        ),
        (
            patient.set("name[99999999999999999999]", "a"),
            "UNKNOWN_ELEMENT Patient.name[99999999999999999999]",
        ),
    ];
    for (result, expected) in results {
        assert_eq!(errors(result), [expected]);
    }
    assert_eq!(patient.to_json(), before);
    patient.set("extension[0].valueString", "x").unwrap(); // Of another type, but it still has one value.
}

#[test]
fn a_created_parent_keeps_the_rules_of_extensions() {
    let nested = Object::new().with("url", "b").with("valueCode", "x");
    let extension = Object::new()
        .with("url", "http://example.org/a")
        .with("extension", [nested]);
    let mut patient = Resource::new("Patient").unwrap();
    patient.add("extension", extension).unwrap();
    let before = patient.to_json();
    for path in [
        "extension[0].valueQuantity.unit",
        "extension[0].valueCode.id",
    ] {
        assert_eq!(
            errors(patient.set(path, "x")),
            ["INVALID_EXTENSION Patient.extension[0]"]
        );
    }
    assert_eq!(patient.to_json(), before);
}

#[test]
fn a_huge_index_is_only_missing() {
    let mut patient = patient();
    let index = usize::MAX;
    assert!(!patient.remove(&format!("name[{index}]")).unwrap());
    assert!(!patient.remove(&format!("name[{index}].text")).unwrap());
    let result = patient.set(&format!("name[{index}].text"), "A");
    assert_eq!(errors(result), ["INVALID_PATH Patient.name"]);
}

/// Such as `Identifier.assigner.identifier.assigner...`, which has no end.
#[test]
fn a_path_is_limited_like_nesting() {
    let mut patient = Resource::new("Patient").unwrap();
    let path = |pairs: usize| {
        format!(
            "managingOrganization.{}display",
            "identifier.assigner.".repeat(pairs)
        )
    };
    // The Patient, its managingOrganization, and two objects for each pair.
    patient.set(&path(49), "A").unwrap();
    assert!(ironfly::parse(&patient.to_json()).is_ok());
    let before = patient.to_json();
    for pairs in [50, 100_000] {
        let result = errors(patient.set(&path(pairs), "A"));
        assert_eq!(result.len(), 1);
        assert!(result.iter().all(|e| e.starts_with("TOO_LARGE")));
    }
    assert_eq!(patient.to_json(), before);
}

/// It is an ordinary element there: https://hl7.org/fhir/R4/examplescenario-definitions.html#ExampleScenario.instance.resourceType
#[test]
fn an_element_can_be_named_resource_type() {
    let mut scenario = Resource::new("ExampleScenario").unwrap();
    let instance = Object::new()
        .with("resourceId", "a")
        .with("resourceType", "Patient");
    scenario.add("instance", instance).unwrap();
    scenario.set("instance[0].resourceType", "Group").unwrap();
    let expected = r#"{"resourceType":"ExampleScenario","instance":[{"resourceId":"a","resourceType":"Group"}]}"#;
    assert_eq!(scenario.to_json(), expected);
}
