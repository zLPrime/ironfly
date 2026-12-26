//! Reads parsed resources the way a gateway or a pipeline would, with the public API only.

#![allow(clippy::indexing_slicing, clippy::unwrap_used)]

use ironfly::{Answer, Category, DateTime, Element, Question, Resource, Time};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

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

/// Most clinical resources point to their patient with `subject` or `patient`.
fn patient_reference(resource: &Resource) -> Option<Cow<'_, str>> {
    let reference = resource
        .get("subject")
        .or_else(|| resource.get("patient"))?;
    reference.get("reference")?.text()
}

#[test]
fn gateway_routes_by_resource_type_and_id() {
    let resource = parse(OBSERVATION);

    assert_eq!(resource.resource_type(), "Observation");
    assert_eq!(resource.get("id").unwrap().text().unwrap(), "weight");
}

#[test]
fn gateway_routes_by_profile() {
    let resource = parse(OBSERVATION);

    let meta = resource.get("meta").into_iter();
    let profiles: Vec<_> = meta
        .flat_map(|meta| meta.all("profile"))
        .filter_map(Element::text)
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

fn row(observation: &Resource) -> Option<Row<'_>> {
    let coding = observation.get("code")?.get("coding")?;
    let quantity = observation.get("valueQuantity")?;
    Some(Row {
        system: coding.get("system")?.text()?,
        code: coding.get("code")?.text()?,
        value: quantity.get("value")?.text()?,
        unit: quantity.get("unit")?.text()?,
        date: observation.get("effective[x]")?.as_date_time()?,
        subject: observation.get("subject")?.get("reference")?.text()?,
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
    let observation = parse(OBSERVATION);

    let mut codings = observation.get("code").unwrap().all("coding");
    let is_loinc = |coding: &&Element| {
        let system = coding.get("system").and_then(Element::text);
        system.is_some_and(|system| system == "http://loinc.org")
    };
    let loinc = codings.find(is_loinc).unwrap();
    assert_eq!(loinc.get("code").unwrap().text().unwrap(), "29463-7");
}

#[test]
fn choices_tell_which_type_they_took() {
    let observation = parse(OBSERVATION);

    let value = observation.get("value[x]").unwrap();
    assert_eq!(value.name(), "value[x]");
    assert_eq!(value.type_name(), "Quantity");
    // The JSON name finds only the alternative it names.
    assert!(observation.get("valueQuantity").is_some());
    assert!(observation.get("valueString").is_none());
}

#[test]
fn decimals_keep_their_text_and_convert_to_numbers() {
    let observation = parse(OBSERVATION);

    let value = observation
        .get("valueQuantity")
        .unwrap()
        .get("value")
        .unwrap();
    assert_eq!(value.type_name(), "decimal");
    assert_eq!(value.text().unwrap(), "185.50");
    assert_eq!(value.as_f64(), Some(185.5));
}

#[test]
fn dates_keep_their_precision() {
    let patient = parse(r#"{"resourceType": "Patient", "birthDate": "1974-12"}"#);

    let birth_date = patient.get("birthDate").unwrap();
    assert_eq!(birth_date.text().unwrap(), "1974-12");
    let expected = DateTime {
        year: 1974,
        month: Some(12),
        day: None,
        time: None,
    };
    assert_eq!(birth_date.as_date_time(), Some(expected));
}

#[test]
fn times_have_no_offset() {
    let observation = parse(
        r#"{"resourceType": "Observation", "status": "final", "code": {"text": "Woke up"}, "valueTime": "09:30:10.250"}"#,
    );

    let value = observation.get("value[x]").unwrap();
    assert_eq!(value.type_name(), "time");
    let expected = Time {
        hour: 9,
        minute: 30,
        second: 10,
        fraction: "250",
        offset: None,
    };
    assert_eq!(value.as_time(), Some(expected));
    assert_eq!(value.as_date_time(), None);
    let weight = parse(OBSERVATION);
    let effective = weight.get("effective[x]").unwrap();
    assert_eq!(effective.as_time(), None); // A dateTime's time is in its DateTime.
}

#[test]
fn primitives_convert_only_to_their_own_type() {
    let patient = parse(PATIENT);

    let active = patient.get("active").unwrap();
    assert_eq!(active.type_name(), "boolean");
    assert_eq!(active.as_bool(), Some(true));
    assert_eq!(active.text().unwrap(), "true");
    assert_eq!(active.as_i32(), None);

    let births = patient.get("multipleBirth[x]").unwrap();
    assert_eq!(births.type_name(), "integer");
    assert_eq!(births.as_i32(), Some(2));
    assert_eq!(births.as_f64(), Some(2.0));

    let id = patient.get("id").unwrap();
    assert_eq!(id.as_bool(), None);
    assert_eq!(id.as_date_time(), None);
    assert!(patient.get("name").unwrap().text().is_none());
}

#[test]
fn strings_are_unescaped() {
    let patient = parse(r#"{"resourceType": "Patient", "name": [{"family": "Café \"Ole\""}]}"#);

    let family = patient.get("name").unwrap().get("family").unwrap();
    assert_eq!(family.text().unwrap(), "Café \"Ole\"");
}

#[test]
fn pipeline_reads_an_extension_by_url() {
    let patient = parse(PATIENT);

    let race = patient.extension(US_CORE_RACE).unwrap();
    let categories: Vec<_> = race
        .extensions("ombCategory")
        .filter_map(|category| category.get("valueCoding")?.get("code")?.text())
        .collect();
    assert_eq!(categories, ["2106-3", "2028-9"]);
    let text = race.extension("text").unwrap().get("value[x]").unwrap();
    assert_eq!(text.text().unwrap(), "White and Asian");
    assert!(patient.extension("http://example.org/unknown").is_none());
}

#[test]
fn pipeline_reads_an_extension_of_a_primitive() {
    let patient = parse(PATIENT);

    let birth_date = patient.get("birthDate").unwrap();
    assert_eq!(birth_date.text().unwrap(), "1974-12-25");
    let birth_time = birth_date.extension(BIRTH_TIME).unwrap();
    let time = birth_time.get("valueDateTime").unwrap().as_date_time();
    assert_eq!(time.unwrap().time.unwrap().offset, Some(-300));
}

#[test]
fn pipeline_reads_every_given_name_in_order() {
    let patient = parse(PATIENT);

    let given: Vec<_> = patient
        .all("name")
        .flat_map(|name| name.all("given"))
        .collect();
    let texts: Vec<_> = given.iter().map(|g| g.text()).collect();
    let texts: Vec<_> = texts.iter().map(Option::as_deref).collect();
    // The last one has only metadata, from `_given`.
    assert_eq!(texts, [Some("Peter"), Some("James"), Some("Jim"), None]);
    assert!(
        given
            .last()
            .unwrap()
            .extension(DATA_ABSENT_REASON)
            .is_some()
    );
}

#[test]
fn pipeline_reads_a_contained_resource() {
    let observation = parse(
        r##"{
          "resourceType": "Observation",
          "contained": [{"resourceType": "Patient", "id": "p1", "birthDate": "1974-12-25"}],
          "status": "final",
          "code": {"text": "Weight"},
          "subject": {"reference": "#p1"}
        }"##,
    );

    let reference = patient_reference(&observation).unwrap();
    let id = reference.strip_prefix('#').unwrap();
    let has_id = |resource: &&Resource| {
        let text = resource.get("id").and_then(Element::text);
        text.is_some_and(|text| text == id)
    };
    let mut contained = observation.all("contained").filter_map(Element::resource);
    let patient = contained.find(has_id).unwrap();
    assert_eq!(patient.resource_type(), "Patient");
    assert_eq!(
        patient.get("birthDate").unwrap().text().unwrap(),
        "1974-12-25"
    );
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

    let resources: Vec<&Resource> = bundle
        .all("entry")
        .filter_map(|entry| entry.get("resource")?.resource())
        .collect();
    let types: Vec<_> = resources.iter().map(|r| r.resource_type()).collect();
    assert_eq!(types, ["Patient", "Observation"]);
    let observation = resources.last().unwrap();
    assert_eq!(row(observation).unwrap().value, "185.50");
}

/// Every decimal anywhere in the tree, such as for a de-identification or unit check.
fn decimals<'a>(elements: impl Iterator<Item = &'a Element>, found: &mut Vec<Cow<'a, str>>) {
    for element in elements {
        if element.type_name() == "decimal" {
            found.extend(element.text());
        }
        decimals(element.children(), found);
        if let Some(resource) = element.resource() {
            decimals(resource.children(), found);
        }
    }
}

#[test]
fn pipeline_walks_every_element() {
    let observation = parse(
        r#"{
          "resourceType": "Observation",
          "status": "final",
          "code": {"text": "Weight"},
          "valueQuantity": {"value": 185.50, "unit": "lbs"},
          "referenceRange": [{"low": {"value": 100.0}, "high": {"value": 200}}]
        }"#,
    );

    let mut found = Vec::new();
    decimals(observation.children(), &mut found);
    assert_eq!(found, ["185.50", "100.0", "200"]);
}

/// What a gateway's terminology server would say.
fn ask_server(question: &Question) -> Answer {
    match (question.system.as_str(), question.code.as_str()) {
        ("http://loinc.org", "29463-7") => Answer::Valid,
        ("http://loinc.org", code) => Answer::Invalid(format!("LOINC has no {code}")),
        _ => Answer::Unknown,
    }
}

const CODES: &str = r#"{
  "resourceType": "Observation",
  "status": "final",
  "code": {
    "coding": [
      {"system": "http://loinc.org", "code": "29463-8"},
      {"system": "http://loinc.org", "code": "29463-7"},
      {"system": "http://loinc.org", "code": "29463-7"},
      {"system": "http://hospital.example/codes", "code": "W1"}
    ]
  }
}"#;

#[test]
fn gateway_rejects_codes_its_server_does_not_have() {
    let observation = parse(CODES);
    assert!(observation.validate().is_ok());

    let mut errors = observation.validate_with(ask_server).unwrap_err();
    assert_eq!(errors[1].category, Category::UncheckedCode);
    assert_eq!(errors[1].path, "Observation.code.coding[3]");
    // A hospital's own codes are fine here.
    errors.retain(|e| e.category != Category::UncheckedCode);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].category, Category::InvalidCode);
    assert_eq!(errors[0].path, "Observation.code.coding[0]");
    assert_eq!(errors[0].message, "LOINC has no 29463-8");
}

#[test]
fn gateway_tells_a_failed_server_from_an_unknown_code() {
    let ask_failing_server = |_: &Question| Err("timeout");
    let mut failure = None;
    let result = parse(CODES).validate_with(|question| {
        ask_failing_server(question).unwrap_or_else(|error| {
            failure = Some(error);
            Answer::Unknown
        })
    });
    // Skipping these, as for a hospital's own codes, would accept every code.
    let errors = result.unwrap_err();
    assert!(errors.iter().all(|e| e.category == Category::UncheckedCode));
    assert_eq!(failure, Some("timeout"));
}

#[test]
fn pipeline_asks_once_for_many_resources() {
    let resources = [parse(CODES), parse(CODES)];

    let mut questions = HashSet::new();
    for resource in &resources {
        let _ = resource.validate_with(|question| {
            questions.insert(question.clone());
            Answer::Unknown
        });
    }
    assert_eq!(questions.len(), 3); // Of eight.

    // One request for all of them could go here.
    let answers: HashMap<Question, Answer> = questions
        .into_iter()
        .map(|question| {
            let answer = ask_server(&question);
            (question, answer)
        })
        .collect();
    for resource in &resources {
        let answer = |q: &Question| answers.get(q).cloned().unwrap_or(Answer::Unknown);
        assert_eq!(resource.validate_with(answer).unwrap_err().len(), 2);
    }
}

#[test]
fn a_question_has_what_a_server_needs() {
    let resource = parse(
        r#"{
          "resourceType": "MolecularSequence",
          "meta": {"tag": [{"system": "http://loinc.org", "version": "2.62", "code": "29463-7"}]},
          "coordinateSystem": 0,
          "structureVariant": [{
            "variantType": {"coding": [{"system": "http://loinc.org", "code": "LA6692-3"}]},
            "extension": [{"url": "http://example.org/x", "valueAttachment": {"contentType": "image/png"}}]
          }]
        }"#,
    );
    let mut questions = Vec::new();
    let errors = resource.validate_with(|question| {
        questions.push(question.clone());
        Answer::Unknown
    });
    let question = |value_set: Option<&str>, system: &str, version: Option<&str>, code: &str| {
        let (value_set, version) = (value_set.map(Into::into), version.map(Into::into));
        let (system, code) = (system.into(), code.into());
        Question {
            value_set,
            system,
            version,
            code,
        }
    };
    let loinc = "http://loinc.org";
    let variant_types = Some("http://loinc.org/vs/LL379-9");
    let mime_types = Some("http://hl7.org/fhir/ValueSet/mimetypes");
    let expected = [
        question(None, loinc, Some("2.62"), "29463-7"),
        question(variant_types, loinc, None, "LA6692-3"),
        question(None, loinc, None, "LA6692-3"),
        question(mime_types, "urn:ietf:bcp:13", None, "image/png"),
    ];
    assert_eq!(questions, expected);
    // The concept, its coding, and the others.
    assert_eq!(errors.unwrap_err().len(), 4);
}

#[test]
fn a_server_rewrites_every_reference() {
    let json = r#"{"resourceType":"Observation","contained":[{"resourceType":"Patient","id":"1"}],"subject":{"reference":"Patient/1"},"performer":[{"display":"Ann"},{"reference":"Patient/1"}],"valueQuantity":{"value":75.50}}"#;
    let mut observation = ironfly::parse(json).unwrap();
    let paths: Vec<_> = observation.walk().into_iter().map(|(p, _)| p).collect();
    assert_eq!(
        paths,
        [
            "contained[0]", // Not what is inside it.
            "subject",
            "subject.reference",
            "performer[0]",
            "performer[0].display",
            "performer[1]",
            "performer[1].reference",
            "value[x]",
            "value[x].value",
        ]
    );
    for path in paths.iter().filter(|p| p.ends_with(".reference")) {
        observation.set(path, "Patient/2").unwrap();
    }
    assert_eq!(
        observation.to_json(),
        json.replace("Patient/1", "Patient/2")
    );
}

#[test]
fn knows_the_types_of_elements() {
    for name in [
        "date",
        "xhtml",
        "HumanName",
        "BackboneElement", // Patient.contact
        "Element",         // Timing.repeat
        "Patient",         // Bundle.entry.resource
    ] {
        assert!(Element::is_type_name(name), "{name}");
    }
    for name in ["Date", "humanName", "DomainResource", "Patient.contact", ""] {
        assert!(!Element::is_type_name(name), "{name}");
    }
}
