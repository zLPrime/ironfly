//! The jobs of `tests/edit.rs` that create a resource, done with classes.

#![allow(clippy::unwrap_used)]

use ironfly::{Error, Object, Resource};
use ironfly_typed::{
    Attachment, Bundle, BundleEntry, Extension, HumanName, New, Observation, ObservationComponent,
    Patient, Quantity,
};

/// Such as `INVALID_TYPE Patient.active`.
fn errors(result: Result<Resource, Vec<Error>>) -> Vec<String> {
    let errors = result.err().unwrap_or_default().into_iter();
    errors
        .map(|e| format!("{} {}", e.category, e.path))
        .collect()
}

#[test]
fn a_new_resource_has_only_a_type() {
    let patient = Patient::new().build().unwrap();
    assert_eq!(patient.to_json(), r#"{"resourceType":"Patient"}"#);
}

#[test]
fn a_patient_is_built_from_code() {
    let name = HumanName::new()
        .r#use("official")
        .family("Chalmers")
        .given(["Peter", "James"]);
    let patient = Patient::new()
        .active(true)
        .birth_date("1974-12-25")
        .multiple_birth_integer(2)
        .name([name])
        .build()
        .unwrap();

    let expected = r#"{"resourceType":"Patient","active":true,"birthDate":"1974-12-25","multipleBirthInteger":2,"name":[{"use":"official","family":"Chalmers","given":["Peter","James"]}]}"#;
    assert_eq!(patient.to_json(), expected);
}

#[test]
fn a_bundle_holds_other_resources() {
    let patient = Patient::new().id("p1").build().unwrap();
    let observation = Observation::new().contained([patient.clone()]);
    let resources = [patient, observation.build().unwrap()];
    let entries = resources.map(|resource| BundleEntry::new().resource(resource));
    let bundle = Bundle::new().r#type("collection").entry(entries);

    let expected = r#"{"resourceType":"Bundle","type":"collection","entry":[{"resource":{"resourceType":"Patient","id":"p1"}},{"resource":{"resourceType":"Observation","contained":[{"resourceType":"Patient","id":"p1"}]}}]}"#;
    assert_eq!(bundle.build().unwrap().to_json(), expected);
}

#[test]
fn values_are_kept_exactly() {
    let quantity = |value: New<Quantity>| Observation::new().value_quantity(value);
    let component = ObservationComponent::new;
    let text = "Caf\u{e9} \"Ole\"\n\\ true";
    for (new, expected) in [
        (
            quantity(Quantity::new().value("75.50").unit("kg")),
            r#""valueQuantity":{"value":75.50,"unit":"kg"}"#,
        ),
        // A whole number fits a decimal.
        (
            quantity(Quantity::new().value(75)),
            r#""valueQuantity":{"value":75}"#,
        ),
        (
            Observation::new().value_string(String::from(text)),
            r#""valueString":"Café \"Ole\"\n\\ true""#,
        ),
        (
            Observation::new().component([
                component().value_time("09:30:00"),
                component().value_integer(-5),
                component().value_boolean(false),
            ]),
            r#""component":[{"valueTime":"09:30:00"},{"valueInteger":-5},{"valueBoolean":false}]"#,
        ),
    ] {
        let expected = format!(r#"{{"resourceType":"Observation",{expected}}}"#);
        assert_eq!(new.build().unwrap().to_json(), expected);
    }
}

/// An `Object` is the metadata of any primitive.
#[test]
fn a_primitive_can_have_only_metadata() {
    let absent = Extension::new()
        .url("http://hl7.org/fhir/StructureDefinition/data-absent-reason")
        .value_code("unknown");
    let metadata = Object::new().with("extension", [absent]);
    let patient = Patient::new().active(metadata.clone()).birth_date(metadata);

    let json = patient.build().unwrap().to_json();
    let extension = r#"{"extension":[{"url":"http://hl7.org/fhir/StructureDefinition/data-absent-reason","valueCode":"unknown"}]}"#;
    let expected =
        format!(r#"{{"resourceType":"Patient","_active":{extension},"_birthDate":{extension}}}"#);
    assert_eq!(json, expected);
}

#[test]
fn build_reports_every_error() {
    let url = "http://example.org/pet";
    let extension = Extension::new;
    let patient = Patient::new()
        .birth_date("yesterday")
        .name([
            HumanName::new(),
            HumanName::new().given(["A", ""]).text("B").text("C"),
        ])
        .deceased_boolean(true)
        .deceased_date_time("2015")
        .photo(Vec::<New<Attachment>>::new())
        .extension([
            extension().url("pet").value_string("cat"),
            extension().url(url),
            extension().url(url).value_string("cat").value_code("cat"),
        ]);
    assert_eq!(
        errors(patient.build()),
        [
            "INVALID_PRIMITIVE Patient.birthDate",
            "EMPTY_ELEMENT Patient.name[0]",
            "INVALID_PRIMITIVE Patient.name[1].given[1]",
            "MALFORMED_JSON Patient.name[1].text",
            "MULTIPLE_CHOICES Patient.deceased[x]",
            "INVALID_CARDINALITY Patient.photo",
            "INVALID_EXTENSION Patient.extension[0]",
            "INVALID_EXTENSION Patient.extension[1]",
            "MULTIPLE_CHOICES Patient.extension[2].value[x]",
        ]
    );
}
