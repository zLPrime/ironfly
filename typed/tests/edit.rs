//! The jobs of `tests/edit.rs` that change a resource, done with classes.

#![allow(clippy::unwrap_used)]

use ironfly::{Error, Object, Resource};
use ironfly_typed::{
    Bundle, BundleEntry, CodeableConcept, Coding, Edit, Extension, HumanName, Narrative, New,
    Observation, Patient, PlainText, Quantity,
};

/// Such as `INVALID_TYPE Patient.active`.
fn errors<T>(result: Result<T, Vec<Error>>) -> Vec<String> {
    let errors = result.err().unwrap_or_default().into_iter();
    errors
        .map(|e| format!("{} {}", e.category, e.path))
        .collect()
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

const PET: &str = "http://example.org/pet";
const PET_JSON: &str = r#"{"extension":[{"url":"http://example.org/pet","valueCode":"cat"}]}"#;

fn pet() -> New<Extension<'static>> {
    Extension::new().url(PET).value_code("cat")
}

#[test]
fn only_its_own_type_can_be_edited() {
    let mut resource = patient();
    assert!(Observation::edit(&mut resource).is_none());
    assert!(Patient::edit(&mut resource).is_some());
}

#[test]
fn set_changes_one_item_or_every_item() {
    let mut resource = patient();
    let mut patient = Patient::edit(&mut resource).unwrap();
    patient.name().at(0).given().at(1).set("Jim").unwrap();
    assert_eq!(resource.to_json(), patient_with("James", "Jim"));

    let mut patient = Patient::edit(&mut resource).unwrap();
    let name = HumanName::new().text("P");
    patient.name().at(0).set(name.clone()).unwrap();
    patient.name().at(1).given().set(["A", "B"]).unwrap();
    patient.birth_date().set("1980").unwrap();
    let expected = r#"{"resourceType":"Patient","name":[{"text":"P"},{"text":"Jim","given":["A","B"]}],"birthDate":"1980"}"#;
    assert_eq!(resource.to_json(), expected);

    let mut patient = Patient::edit(&mut resource).unwrap();
    patient.name().set([name]).unwrap();
    assert!(resource.to_json().contains(r#""name":[{"text":"P"}],"#));
}

#[test]
fn missing_parents_are_created() {
    let mut resource = Patient::new().build().unwrap();
    let mut patient = Patient::edit(&mut resource).unwrap();
    let mut meta = patient.meta();
    meta.last_updated().set("2026-12-22T09:30:10Z").unwrap();
    meta.profile().add("http://example.org/p").unwrap();
    let mut status = patient.marital_status();
    status.coding().add(Coding::new().code("M")).unwrap();

    let expected = r#"{"resourceType":"Patient","meta":{"lastUpdated":"2026-12-22T09:30:10Z","profile":["http://example.org/p"]},"maritalStatus":{"coding":[{"code":"M"}]}}"#;
    assert_eq!(resource.to_json(), expected);
}

#[test]
fn add_appends_an_item() {
    let mut resource = patient();
    let mut patient = Patient::edit(&mut resource).unwrap();
    patient.name().at(0).given().add("Tom").unwrap();
    patient.name().add(HumanName::new().text("T")).unwrap();

    let expected = patient_with(r#""James"]"#, r#""James","Tom"]"#)
        .replace(r#"{"text":"Jim"}"#, r#"{"text":"Jim"},{"text":"T"}"#);
    assert_eq!(resource.to_json(), expected);
}

#[test]
fn remove_tells_whether_it_was_there() {
    let mut resource = patient();
    let mut patient = Patient::edit(&mut resource).unwrap();
    assert!(patient.name().at(0).given().at(0).remove().unwrap());
    assert!(patient.name().at(0).given().remove().unwrap());
    assert!(patient.name().at(1).remove().unwrap());
    assert!(patient.birth_date().remove().unwrap());

    assert!(!patient.birth_date().remove().unwrap());
    assert!(!patient.name().at(usize::MAX).remove().unwrap());
    assert!(!patient.name().at(7).text().remove().unwrap());
    assert!(!patient.meta().tag().remove().unwrap());
    assert!(!patient.deceased_boolean().remove().unwrap());
    let expected = r#"{"resourceType":"Patient","name":[{"family":"Chalmers"}]}"#;
    assert_eq!(resource.to_json(), expected);
}

#[test]
fn a_nested_resource_is_edited_with_its_own_class() {
    let entries = [BundleEntry::new().resource(patient()), BundleEntry::new()];
    let [with_patient, empty] = entries;
    let empty = empty.full_url("http://example.org/1");
    let mut resource = Bundle::new().entry([with_patient, empty]).build().unwrap();
    let mut bundle = Bundle::edit(&mut resource).unwrap();
    assert!(Observation::edit(bundle.entry().at(0).resource()).is_none());
    assert!(Patient::edit(bundle.entry().at(1).resource()).is_none());
    assert!(Patient::edit(bundle.entry().at(2).resource()).is_none());

    let mut entry = bundle.entry().at(0);
    let mut patient = Patient::edit(entry.resource()).unwrap();
    patient.birth_date().set("1980").unwrap();
    assert_eq!(
        errors(patient.birth_date().set("yesterday")),
        ["INVALID_PRIMITIVE Bundle.entry[0].resource.birthDate"]
    );
    let device = Resource::new("Device").unwrap();
    patient.contained().add(device).unwrap();
    let organization = Resource::new("Organization").unwrap();
    bundle.entry().at(1).resource().set(organization).unwrap();

    let json = resource.to_json();
    let nested = patient_with(
        r#""birthDate":"1974-12-25""#,
        r#""birthDate":"1980","contained":[{"resourceType":"Device"}]"#,
    );
    let expected = format!(
        r#"{{"resourceType":"Bundle","entry":[{{"resource":{nested}}},{{"fullUrl":"http://example.org/1","resource":{{"resourceType":"Organization"}}}}]}}"#
    );
    assert_eq!(json, expected);

    // A contained one is two resources deep.
    let mut bundle = Bundle::edit(&mut resource).unwrap();
    let mut entry = bundle.entry().at(0);
    let mut patient = Patient::edit(entry.resource()).unwrap();
    assert!(Patient::edit(patient.contained().at(0)).is_none());
    assert!(ironfly_typed::Device::edit(patient.contained().at(0)).is_some());
}

#[test]
fn a_choice_is_named_with_its_type() {
    let mut resource = Observation::new().build().unwrap();
    let mut observation = Observation::edit(&mut resource).unwrap();
    observation.value_quantity().value().set("75.50").unwrap();
    observation.value_quantity().unit().set("kg").unwrap();
    // Of another type, it can only be replaced as a whole.
    assert_eq!(
        errors(observation.value_period().start().set("2015")),
        ["MULTIPLE_CHOICES Observation.value[x]"]
    );
    assert!(!observation.value_string().remove().unwrap());
    let expected = r#"{"resourceType":"Observation","valueQuantity":{"value":75.50,"unit":"kg"}}"#;
    assert_eq!(resource.to_json(), expected);

    let mut observation = Observation::edit(&mut resource).unwrap();
    observation.value_string().set("heavy").unwrap();
    let quantity = Quantity::new().value(75);
    observation.value_quantity().set(quantity).unwrap();
    assert!(observation.value_quantity().remove().unwrap());
    assert_eq!(resource.to_json(), r#"{"resourceType":"Observation"}"#);
}

#[test]
fn a_primitive_keeps_what_isnt_set() {
    let mut resource = patient();
    let mut patient = Patient::edit(&mut resource).unwrap();
    patient.birth_date().extension().add(pet()).unwrap();
    patient.birth_date().set("1974").unwrap();
    let mut birth_date = patient.birth_date();
    let mut extension = birth_date.extension().at(0);
    extension.value_code().set("dog").unwrap();
    let expected = patient_with(
        r#""1974-12-25""#,
        &format!(r#""1974","_birthDate":{}"#, PET_JSON.replace("cat", "dog")),
    );
    assert_eq!(resource.to_json(), expected);

    let mut patient = Patient::edit(&mut resource).unwrap();
    let id = Object::new().with("id", "a");
    patient.birth_date().set(id).unwrap();
    let expected = patient_with(r#""1974-12-25""#, r#""1974","_birthDate":{"id":"a"}"#);
    assert_eq!(resource.to_json(), expected);
}

/// The type tells that they can't have extensions. `Mistakes` in `lib.rs` has what that prevents.
#[test]
fn some_text_has_no_metadata() {
    let mut resource = Patient::new().id("a").build().unwrap();
    let mut patient = Patient::edit(&mut resource).unwrap();
    let id: Edit<PlainText> = patient.id();
    id.set("p1").unwrap();
    patient.name().add(HumanName::new().id("n1")).unwrap();
    patient.extension().add(pet()).unwrap();
    let text = Narrative::new().status("empty").div("<div/>");
    patient.text().set(text).unwrap();

    let patient = Patient::read(&resource).unwrap();
    let texts: [PlainText; 4] = [
        patient.id().unwrap(),
        patient.name().next().unwrap().id().unwrap(),
        patient.extension().next().unwrap().url().unwrap(),
        patient.text().unwrap().div().unwrap(),
    ];
    let [id, name_id, url, div] = texts.map(|t| t.text().unwrap());
    assert_eq!([id, name_id, div], ["p1", "n1", "<div/>"]);
    assert_eq!(
        Some(url),
        resource
            .get("extension")
            .unwrap()
            .get("url")
            .unwrap()
            .text()
    );
}

/// The JSON has `null` for each.
#[test]
fn some_items_have_only_metadata() {
    let mut resource = patient();
    let mut patient = Patient::edit(&mut resource).unwrap();
    let metadata = Object::new().with("extension", [pet()]);
    patient.name().at(0).given().add(metadata).unwrap();
    let expected = patient_with(
        r#""James"]"#,
        &format!(r#""James",null],"_given":[null,null,{PET_JSON}]"#),
    );
    assert_eq!(resource.to_json(), expected);
}

#[test]
fn an_edit_with_an_error_changes_nothing() {
    let mut resource = patient();
    let mut patient = Patient::edit(&mut resource).unwrap();
    let text = || HumanName::new().text("A");
    let concept = CodeableConcept::new().text("A").text("B");

    let results = [
        (
            patient.name().at(2).set(text()),
            "INVALID_CARDINALITY Patient.name",
        ),
        (
            patient.photo().at(0).title().set("A"),
            "INVALID_CARDINALITY Patient.photo",
        ),
        (
            patient.name().add(HumanName::new()),
            "EMPTY_ELEMENT Patient.name[2]",
        ),
        (
            patient.name().set(Vec::<New<HumanName>>::new()),
            "INVALID_CARDINALITY Patient.name",
        ),
        (
            patient.meta().last_updated().set("today"),
            "INVALID_PRIMITIVE Patient.meta.lastUpdated",
        ),
        (
            patient.name().at(1).text().remove().map(drop),
            "EMPTY_ELEMENT Patient.name[1]",
        ),
        (
            patient.extension().add(Extension::new().url(PET)),
            "INVALID_EXTENSION Patient.extension[0]",
        ),
        (
            patient.marital_status().set(concept),
            "MALFORMED_JSON Patient.maritalStatus.text",
        ),
    ];
    for (result, expected) in results {
        assert_eq!(errors(result), [expected]);
    }
    assert_eq!(resource.to_json(), PATIENT);
}

/// Both ways work on the same resource.
#[test]
fn a_function_can_take_an_edit() {
    fn anonymize(mut name: Edit<HumanName>) {
        name.family().remove().unwrap();
        name.given().at(0).set("P").unwrap();
    }
    let mut resource = patient();
    anonymize(Patient::edit(&mut resource).unwrap().name().at(0));
    resource.remove("name[0].given[1]").unwrap();
    let expected = patient_with(
        r#""family":"Chalmers","given":["Peter","James"]"#,
        r#""given":["P"]"#,
    );
    assert_eq!(resource.to_json(), expected);
}
