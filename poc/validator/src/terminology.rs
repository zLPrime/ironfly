//! Asks a terminology server about the codes R4 doesn't list. Who uses it sends the text.

use ironfly::{Answer, Object, Question, Resource};
use std::collections::{HashMap, HashSet};

/// What a terminology server says about codes R4 doesn't list. Without any, those codes are counted, not checked.
///
/// ```
/// use ironfly_validator::{Answers, requests, validate};
///
/// # fn post(url: &str, body: &str) -> String {
/// #     r#"{"resourceType":"Parameters","parameter":[{"name":"validation","resource":{"resourceType":"Parameters","parameter":[{"name":"result","valueBoolean":true}]}}]}"#.into()
/// # }
/// let patient = r#"{"resourceType":"Patient","photo":[{"contentType":"image/png"}]}"#;
/// let mut answers = Answers::default();
/// for request in requests(&answers.questions([patient]))? {
///     let response = post(&format!("https://tx.fhir.org/r4/{}", request.path), &request.body);
///     answers.read(&request, &response)?;
/// }
/// let issues = validate(patient, &answers);
/// # assert!(issues.iter().all(|issue| !issue.id.contains("CODE")));
/// # Ok::<(), String>(())
/// ```
#[derive(Debug, Default)]
pub struct Answers(pub(crate) HashMap<Question, Answer>);

/// Up to 100 questions for a server.
#[derive(Debug)]
pub struct Request {
    /// Below the server's address: `CodeSystem/$batch-validate-code`, or the same of `ValueSet`.
    pub path: &'static str,
    /// To send with POST, as `application/fhir+json`.
    pub body: String,
    questions: Vec<Question>,
}

impl Answers {
    /// What these resources ask that has no answer yet, each once, in their order. None for one that isn't valid R4 JSON.
    pub fn questions<T: AsRef<str>>(&self, jsons: impl IntoIterator<Item = T>) -> Vec<Question> {
        let mut seen = HashSet::new();
        let mut questions = Vec::new();
        for json in jsons {
            let Ok(resource) = ironfly::parse(json.as_ref()) else {
                continue;
            };
            // Whatever the answers, the questions are the same.
            let _ = resource.validate_with(|question| {
                if !self.0.contains_key(question) && seen.insert(question.clone()) {
                    questions.push(question.clone());
                }
                Answer::Valid
            });
        }
        questions
    }

    /// Adds the server's answers to a request. If it failed, says why and adds none.
    pub fn read(&mut self, request: &Request, response: &str) -> Result<(), String> {
        let response = ironfly::parse(response).map_err(|errors| text(&errors))?;
        let validations = response
            .all("parameter")
            .filter(|parameter| is_named(parameter, "validation"));
        let resources: Vec<_> = validations
            .map(|parameter| parameter.get("resource")?.resource())
            .collect();
        let (found, asked) = (resources.len(), request.questions.len());
        if found != asked {
            return Err(format!("{found} answers to {asked} questions"));
        }
        let answers = request.questions.iter().zip(resources);
        let answers = answers.map(|(question, resource)| {
            let answer = resource.ok_or_else(|| "no result".into()).and_then(answer);
            let answer = answer.map_err(|e| format!("{} {}: {e}", question.system, question.code));
            Ok((question.clone(), answer?))
        });
        let answers: Vec<_> = answers.collect::<Result<_, String>>()?;
        self.0.extend(answers);
        Ok(())
    }
}

/// The requests that ask these questions. An error if one isn't valid R4, which those of a resource always are.
pub fn requests(questions: &[Question]) -> Result<Vec<Request>, String> {
    let (sets, systems): (Vec<_>, Vec<_>) = questions
        .iter()
        .cloned()
        .partition(|q| q.value_set.is_some());
    let mut requests = Vec::new();
    for (path, questions) in [
        ("CodeSystem/$batch-validate-code", systems),
        ("ValueSet/$batch-validate-code", sets),
    ] {
        for questions in questions.chunks(100) {
            let validations = questions.iter().map(|question| {
                let resource = parameters(validation(question))?;
                Ok(Object::new()
                    .with("name", "validation")
                    .with("resource", resource))
            });
            let body = parameters(validations.collect::<Result<_, String>>()?)?.to_json();
            let questions = questions.to_vec();
            requests.push(Request {
                path,
                body,
                questions,
            });
        }
    }
    Ok(requests)
}

fn parameters(parameters: Vec<Object>) -> Result<Resource, String> {
    let object = Object::new().with("parameter", parameters);
    Resource::from_object("Parameters", object).map_err(|errors| text(&errors))
}

/// The parameters of [`CodeSystem/$validate-code`](https://hl7.org/fhir/R4/codesystem-operation-validate-code.html),
/// or of [`ValueSet/$validate-code`](https://hl7.org/fhir/R4/valueset-operation-validate-code.html).
fn validation(question: &Question) -> Vec<Object> {
    let parameter =
        |name: &str, value: &str, text: &str| Object::new().with("name", name).with(value, text);
    let url = question.value_set.as_ref().unwrap_or(&question.system);
    let mut parameters = vec![
        parameter("url", "valueUri", url),
        parameter("code", "valueCode", &question.code),
    ];
    let mut version = "version";
    if question.value_set.is_some() {
        parameters.push(parameter("system", "valueUri", &question.system));
        version = "systemVersion";
    }
    if let Some(text) = &question.version {
        parameters.push(parameter(version, "valueString", text));
    }
    parameters
}

fn answer(resource: &Resource) -> Result<Answer, String> {
    let find = |name| resource.all("parameter").find(|p| is_named(p, name));
    let Some(is_valid) = find("result").and_then(|p| p.get("valueBoolean")?.as_bool()) else {
        // An OperationOutcome: the server doesn't know the value set, or it failed.
        let issue = resource.get("issue");
        if issue.and_then(|i| i.get("code")?.text()).as_deref() == Some("not-found") {
            return Ok(Answer::Unknown);
        }
        let why = issue.and_then(|i| i.get("details")?.get("text")?.text());
        return Err(why.map_or("no result".into(), Into::into));
    };
    if is_valid {
        return Ok(Answer::Valid);
    }
    if find("x-caused-by-unknown-system").is_some() {
        return Ok(Answer::Unknown);
    }
    let why = find("message").and_then(|p| p.get("valueString")?.text());
    let why = why.map_or("the server gives no reason".into(), Into::into);
    Ok(Answer::Invalid(why))
}

fn is_named(parameter: &ironfly::Element, name: &str) -> bool {
    parameter.get("name").and_then(|n| n.text()).as_deref() == Some(name)
}

/// The first is enough: a server's text is not for the user to repair.
fn text(errors: &[ironfly::Error]) -> String {
    errors.first().map_or(String::new(), |error| {
        format!("{} {}: {}", error.category, error.path, error.message)
    })
}
