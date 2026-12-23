//! The jobs of `tests/usage.rs`, done with classes.

#![allow(clippy::panic, clippy::unwrap_used)]

use ironfly::{DateTime, Resource, Time};
use ironfly_typed::{
    AllergyIntolerance, Bundle, Coding, Extension, ExtensionValue, Observation,
    ObservationEffective, ObservationValue, Patient, PatientMultipleBirth,
};
use std::borrow::Cow;

const OBSERVATION: &str = r#"{
  "resourceType": "Observation",
  "id": "weight",
  "meta": {
    "profile": [
      "http://hl7.org/fhir/StructureDefinition/bodyweight",
      "http://hl7.org/fhir/StructureDefinition/vitalsigns"
    ]
  },
  "status": "final",
  "code": {
    "coding": [
      {"system": "http://snomed.info/sct", "code": "27113001", "display": "Body weight"},
      {"system": "http://loinc.org", "code": "29463-7", "display": "Body Weight"}
    ]
  },
  "subject": {"reference": "Patient/example"},
  "effectiveDateTime": "2016-03-28T09:30:10.250+01:00",
  "valueQuantity": {
    "value": 185.50,
    "unit": "lbs",
    "system": "http://unitsofmeasure.org",
    "code": "[lb_av]"
  }
}"#;

const US_CORE_RACE: &str = "http://hl7.org/fhir/us/core/StructureDefinition/us-core-race";
const BIRTH_TIME: &str = "http://hl7.org/fhir/StructureDefinition/patient-birthTime";
const DATA_ABSENT_REASON: &str = "http://hl7.org/fhir/StructureDefinition/data-absent-reason";

const PATIENT: &str = r#"{
  "resourceType": "Patient",
  "id": "example",
  "extension": [
    {
      "url": "http://hl7.org/fhir/us/core/StructureDefinition/us-core-race",
      "extension": [
        {
          "url": "ombCategory",
          "valueCoding": {"system": "urn:oid:2.16.840.1.113883.6.238", "code": "2106-3", "display": "White"}
        },
        {
          "url": "ombCategory",
          "valueCoding": {"system": "urn:oid:2.16.840.1.113883.6.238", "code": "2028-9", "display": "Asian"}
        },
        {"url": "text", "valueString": "White and Asian"}
      ]
    }
  ],
  "active": true,
  "name": [
    {"use": "official", "family": "Chalmers", "given": ["Peter", "James"]},
    {
      "use": "usual",
      "given": ["Jim", null],
      "_given": [
        null,
        {"extension": [{"url": "http://hl7.org/fhir/StructureDefinition/data-absent-reason", "valueCode": "masked"}]}
      ]
    }
  ],
  "_gender": {
    "extension": [
      {"url": "http://hl7.org/fhir/StructureDefinition/data-absent-reason", "valueCode": "unknown"}
    ]
  },
  "birthDate": "1974-12-25",
  "_birthDate": {
    "extension": [
      {"url": "http://hl7.org/fhir/StructureDefinition/patient-birthTime", "valueDateTime": "1974-12-25T14:35:45-05:00"}
    ]
  },
  "multipleBirthInteger": 2
}"#;

fn parse(json: &str) -> Resource {
    ironfly::parse(json).unwrap()
}

/// Each class names the element itself, so there is one line for each type.
fn patient_reference(resource: &Resource) -> Option<Cow<'_, str>> {
    let reference = if let Some(observation) = Observation::read(resource) {
        observation.subject()
    } else {
        AllergyIntolerance::read(resource)?.patient()
    };
    reference?.reference()?.text()
}

#[test]
fn gateway_routes_by_resource_type_and_id() {
    let resource = parse(OBSERVATION);

    assert!(Patient::read(&resource).is_none());
    let observation = Observation::read(&resource).unwrap();
    assert_eq!(observation.id().unwrap().text().unwrap(), "weight");
}

#[test]
fn gateway_routes_by_profile() {
    let resource = parse(OBSERVATION);

    let meta = Observation::read(&resource).unwrap().meta().into_iter();
    let profiles: Vec<_> = meta
        .flat_map(|meta| meta.profile())
        .filter_map(|profile| profile.text())
        .collect();
    assert_eq!(
        profiles,
        [
            "http://hl7.org/fhir/StructureDefinition/bodyweight",
            "http://hl7.org/fhir/StructureDefinition/vitalsigns",
        ]
    );
}

#[test]
fn gateway_routes_by_patient() {
    let observation = parse(OBSERVATION);
    let allergy = parse(
        r#"{"resourceType": "AllergyIntolerance", "patient": {"reference": "Patient/example"}}"#,
    );
    let patient = parse(PATIENT);

    assert_eq!(patient_reference(&observation).unwrap(), "Patient/example");
    assert_eq!(patient_reference(&allergy).unwrap(), "Patient/example");
    assert!(patient_reference(&patient).is_none());
}

/// What a pipeline might store for each Observation.
#[derive(Debug, PartialEq)]
struct Row<'a> {
    system: Cow<'a, str>,
    code: Cow<'a, str>,
    value: Cow<'a, str>,
    unit: Cow<'a, str>,
    date: DateTime<'a>,
    subject: Cow<'a, str>,
}

fn row(resource: &Resource) -> Option<Row<'_>> {
    let observation = Observation::read(resource)?;
    let coding = observation.code()?.coding().next()?;
    let ObservationValue::Quantity(quantity) = observation.value()? else {
        return None;
    };
    let ObservationEffective::DateTime(date) = observation.effective()? else {
        return None;
    };
    Some(Row {
        system: coding.system()?.text()?,
        code: coding.code()?.text()?,
        value: quantity.value()?.text()?,
        unit: quantity.unit()?.text()?,
        date: date.value()?,
        subject: observation.subject()?.reference()?.text()?,
    })
}

#[test]
fn pipeline_extracts_an_observation() {
    let observation = parse(OBSERVATION);

    let time = Time {
        hour: 9,
        minute: 30,
        second: 10,
        fraction: "250",
        offset: Some(60),
    };
    let expected = Row {
        system: "http://snomed.info/sct".into(),
        code: "27113001".into(),
        value: "185.50".into(), // Not 185.5.
        unit: "lbs".into(),
        date: DateTime {
            year: 2016,
            month: Some(3),
            day: Some(28),
            time: Some(time),
        },
        subject: "Patient/example".into(),
    };
    assert_eq!(row(&observation).unwrap(), expected);
}

#[test]
fn pipeline_finds_a_coding_by_system() {
    let resource = parse(OBSERVATION);

    let code = Observation::read(&resource).unwrap().code().unwrap();
    let is_loinc = |coding: &Coding| {
        let system = coding.system().and_then(|system| system.text());
        system.is_some_and(|system| system == "http://loinc.org")
    };
    let loinc = code.coding().find(is_loinc).unwrap();
    assert_eq!(loinc.code().unwrap().text().unwrap(), "29463-7");
}

fn number(resource: &Resource) -> Option<(Cow<'_, str>, Option<f64>)> {
    match Observation::read(resource)?.value()? {
        ObservationValue::Quantity(quantity) => {
            let value = quantity.value()?;
            Some((value.text()?, value.as_f64()))
        }
        ObservationValue::Integer(value) => Some((value.text()?, value.value().map(f64::from))),
        _ => None,
    }
}

#[test]
fn choices_tell_which_type_they_took() {
    let weight = parse(OBSERVATION);
    let count = parse(r#"{"resourceType": "Observation", "valueInteger": 3}"#);
    let text = parse(r#"{"resourceType": "Observation", "valueString": "heavy"}"#);
    let none = parse(r#"{"resourceType": "Observation"}"#);

    // A decimal keeps its text and converts to a number.
    assert_eq!(number(&weight).unwrap(), ("185.50".into(), Some(185.5)));
    assert_eq!(number(&count).unwrap(), ("3".into(), Some(3.0)));
    assert_eq!(number(&text), None);
    assert!(Observation::read(&none).unwrap().value().is_none());
}

#[test]
fn dates_keep_their_precision() {
    let resource = parse(r#"{"resourceType": "Patient", "birthDate": "1974-12"}"#);

    let birth_date = Patient::read(&resource).unwrap().birth_date().unwrap();
    assert_eq!(birth_date.text().unwrap(), "1974-12");
    let expected = DateTime {
        year: 1974,
        month: Some(12),
        day: None,
        time: None,
    };
    assert_eq!(birth_date.value(), Some(expected));
}

#[test]
fn times_have_no_offset() {
    let resource = parse(r#"{"resourceType": "Observation", "valueTime": "09:30:10.250"}"#);

    let value = Observation::read(&resource).unwrap().value();
    let Some(ObservationValue::Time(time)) = value else {
        panic!("{value:?}");
    };
    let expected = Time {
        hour: 9,
        minute: 30,
        second: 10,
        fraction: "250",
        offset: None,
    };
    assert_eq!(time.value(), Some(expected));
}

#[test]
fn primitives_have_values_of_their_own_type() {
    let resource = parse(PATIENT);
    let patient = Patient::read(&resource).unwrap();

    let active = patient.active().unwrap();
    assert_eq!(active.value(), Some(true));
    assert_eq!(active.text().unwrap(), "true");
    let births = patient.multiple_birth();
    let Some(PatientMultipleBirth::Integer(births)) = births else {
        panic!("{births:?}");
    };
    assert_eq!(births.value(), Some(2));
}

#[test]
fn strings_are_unescaped() {
    let resource = parse(r#"{"resourceType": "Patient", "name": [{"family": "Café \"Ole\""}]}"#);

    let name = Patient::read(&resource).unwrap().name().next().unwrap();
    assert_eq!(name.family().unwrap().text().unwrap(), "Café \"Ole\"");
}

fn text_of<'a>(extension: &Extension<'a>) -> Option<Cow<'a, str>> {
    match extension.value()? {
        ExtensionValue::Code(text) | ExtensionValue::String(text) => text.text(),
        ExtensionValue::Coding(coding) => coding.code()?.text(),
        _ => None,
    }
}

/// `generic` finds it by URL, and `read` gives its class.
#[test]
fn pipeline_reads_an_extension_by_url() {
    let resource = parse(PATIENT);
    let patient = Patient::read(&resource).unwrap();

    let race = patient.generic().extension(US_CORE_RACE).unwrap();
    let categories: Vec<_> = race
        .extensions("ombCategory")
        .filter_map(|category| text_of(&Extension::read(category)?))
        .collect();
    assert_eq!(categories, ["2106-3", "2028-9"]);

    let race = patient.extension().next().unwrap();
    assert_eq!(race.url().unwrap().text().unwrap(), US_CORE_RACE);
    let text = race.extension().last().unwrap();
    assert_eq!(text_of(&text).unwrap(), "White and Asian");
    // A name isn't an Extension.
    let name = patient.name().next().unwrap();
    assert!(Extension::read(name.generic()).is_none());
}

#[test]
fn pipeline_reads_an_extension_of_a_primitive() {
    let resource = parse(PATIENT);
    let patient = Patient::read(&resource).unwrap();

    let birth_date = patient.birth_date().unwrap();
    assert_eq!(birth_date.text().unwrap(), "1974-12-25");
    let birth_time = birth_date.generic().extension(BIRTH_TIME).unwrap();
    let birth_time = Extension::read(birth_time).unwrap().value();
    let Some(ExtensionValue::DateTime(time)) = birth_time else {
        panic!("{birth_time:?}");
    };
    assert_eq!(time.value().unwrap().time.unwrap().offset, Some(-300));

    // Without a value, it is still there.
    let gender = patient.gender().unwrap();
    assert!(gender.text().is_none());
    let reason = gender.extension().next().unwrap();
    assert_eq!(text_of(&reason).unwrap(), "unknown");
}

#[test]
fn pipeline_reads_every_given_name_in_order() {
    let resource = parse(PATIENT);

    let names = Patient::read(&resource).unwrap().name();
    let given: Vec<_> = names.flat_map(|name| name.given()).collect();
    let texts: Vec<_> = given.iter().map(|g| g.text()).collect();
    let texts: Vec<_> = texts.iter().map(Option::as_deref).collect();
    // The last one is a `null`, with only metadata from `_given`.
    assert_eq!(texts, [Some("Peter"), Some("James"), Some("Jim"), None]);
    let reason = given.last().unwrap().extension().next().unwrap();
    assert_eq!(reason.url().unwrap().text().unwrap(), DATA_ABSENT_REASON);
    assert_eq!(text_of(&reason).unwrap(), "masked");
}

#[test]
fn pipeline_reads_a_contained_resource() {
    let resource = parse(
        r##"{
          "resourceType": "Observation",
          "contained": [
            {"resourceType": "Device", "id": "d1"},
            {"resourceType": "Patient", "id": "p1", "birthDate": "1974-12-25"}
          ],
          "status": "final",
          "code": {"text": "Weight"},
          "subject": {"reference": "#p1"}
        }"##,
    );

    let reference = patient_reference(&resource).unwrap();
    let id = reference.strip_prefix('#').unwrap();
    let observation = Observation::read(&resource).unwrap();
    assert_eq!(observation.contained().count(), 2);
    let mut patients = observation.contained().filter_map(Patient::read);
    let patient = patients.next().unwrap();
    assert_eq!(patient.id().unwrap().text().unwrap(), id);
    assert_eq!(patient.birth_date().unwrap().value().unwrap().year, 1974);
}

#[test]
fn pipeline_reads_bundle_entries() {
    let bundle = parse(&format!(
        r#"{{
          "resourceType": "Bundle",
          "type": "collection",
          "entry": [
            {{"fullUrl": "http://example.org/Patient/example", "resource": {PATIENT}}},
            {{"fullUrl": "http://example.org/Observation/weight", "resource": {OBSERVATION}}}
          ]
        }}"#
    ));

    let bundle = Bundle::read(&bundle).unwrap();
    assert_eq!(bundle.r#type().unwrap().text().unwrap(), "collection");
    let resources: Vec<&Resource> = bundle
        .entry()
        .filter_map(|entry| entry.resource())
        .collect();
    let types: Vec<_> = resources.iter().map(|r| r.resource_type()).collect();
    assert_eq!(types, ["Patient", "Observation"]);
    assert_eq!(row(resources.last().unwrap()).unwrap().value, "185.50");
}
