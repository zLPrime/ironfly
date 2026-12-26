//! Reports what is wrong with a FHIR R4 resource, like the HL7 validator.
//!
//! ```
//! use ironfly_validator::{Answers, validate};
//!
//! let patient = r#"{"resourceType":"Patient","contact":[{"gender":"female"}]}"#;
//! let issues = validate(patient, &Answers::default());
//! let error = issues.iter().find(|issue| issue.is_error()).unwrap();
//! assert_eq!((&*error.id, &*error.path), ("pat-1", "Patient.contact[0]"));
//! ```
//!
//! It only takes and gives text: files, processes and the network are for the programs that use it.
//! `docs/spec.md` lists what it checks. What it doesn't is an issue too, of severity `information`.

mod dates;
mod follow;
mod issue;
mod place;
mod resources;
mod rules;
mod tree;
mod types;
#[path = "../../anonymizer/src/walk.rs"]
#[allow(dead_code)] // It needs only some of it.
mod walk;
mod xhtml;

pub use issue::{Issue, Severity, outcome};

use ironfly::{Answer, Question};
use std::collections::{BTreeMap, HashMap};

/// What a terminology server says about codes R4 doesn't list. Without any, those codes are counted, not checked.
#[derive(Debug, Default)]
pub struct Answers(HashMap<Question, Answer>);

/// Everything wrong with it, in the order of the JSON, and what it couldn't check. Never empty.
pub fn validate(json: &str, answers: &Answers) -> Vec<Issue> {
    let mut issues = match ironfly::parse(json) {
        Err(errors) => errors.into_iter().map(Issue::from).collect(),
        Ok(resource) => {
            let mut issues = follow::follow(&resource);
            let mut unasked: BTreeMap<String, usize> = BTreeMap::new();
            let result = resource.validate_with(|question| match answers.0.get(question) {
                Some(answer) => answer.clone(),
                None => {
                    *unasked.entry(question.system.clone()).or_default() += 1;
                    Answer::Valid
                }
            });
            issues.extend(result.err().into_iter().flatten().map(Issue::from));
            issues.extend(rules::check(&resource));
            issues.extend(unasked.into_iter().map(|(system, count)| {
                let codes = if count == 1 { "code" } else { "codes" };
                let text =
                    format!("{count} {codes} of {system} not checked, as R4 doesn't list them");
                Issue::information("UNCHECKED_CODES", resource.resource_type(), text)
            }));
            issues
        }
    };
    if issues.is_empty() {
        issues.push(Issue::information("ALL_OK", "", "All OK".into()));
    }
    place::place(json, &mut issues);
    issues.sort_by_key(|issue| (issue.line, issue.column));
    issues
}
