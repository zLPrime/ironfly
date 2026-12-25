//! Checks what R4 asks of a resource beyond what `parse` needs to read it.

use crate::{
    Answer, Category, Error, Question, Resource,
    meta::{self, ValueSet},
    model::{Element, Value},
    parser::{error, find_resource},
};

impl Resource {
    /// Checks it, and the resources nested in it, against the official R4 definitions.
    ///
    /// ```
    /// let json = r#"{"resourceType":"Observation","status":"final"}"#;
    /// let errors = ironfly::parse(json).unwrap().validate().unwrap_err();
    /// assert_eq!(errors.len(), 1);
    /// assert_eq!(errors[0].category, ironfly::Category::MissingElement);
    /// assert_eq!(errors[0].path, "Observation.code");
    /// ```
    ///
    /// Returns every error: missing required elements, references to a type that isn't allowed,
    /// and codes outside a required value set.
    pub fn validate(&self) -> Result<(), Vec<Error>> {
        self.check(None)
    }

    /// Like [`Resource::validate`], and asks `answer` about each code R4 doesn't list, such as those of LOINC.
    ///
    /// ```
    /// use ironfly::{Answer, Category, Question};
    ///
    /// let json = r#"{"resourceType":"Observation","status":"final",
    ///     "code":{"coding":[{"system":"http://loinc.org","code":"29463-8"}]}}"#;
    /// let observation = ironfly::parse(json).unwrap();
    /// let answer = |question: &Question| match (question.system.as_str(), question.code.as_str()) {
    ///     ("http://loinc.org", "29463-7") => Answer::Valid, // A terminology server knows the rest.
    ///     ("http://loinc.org", _) => Answer::Invalid("LOINC doesn't have it".into()),
    ///     _ => Answer::Unknown,
    /// };
    /// let errors = observation.validate_with(answer).unwrap_err();
    /// assert_eq!(errors[0].category, Category::InvalidCode);
    /// assert_eq!(errors[0].path, "Observation.code.coding[0]");
    /// ```
    ///
    /// It asks about each Coding and Quantity with a `system` and `code`, unless R4 lists that code, and about each code
    /// whose required value set R4 doesn't list, such as MIME types.
    /// [`Answer::Unknown`] is an error too, [`Category::UncheckedCode`].
    ///
    /// It asks again about a code it has seen, and its questions never depend on the answers.
    /// So to ask a server only once, collect the questions first, then validate with its answers.
    pub fn validate_with(
        &self,
        mut answer: impl FnMut(&Question) -> Answer,
    ) -> Result<(), Vec<Error>> {
        self.check(Some(&mut answer))
    }

    fn check(&self, ask: Option<Ask>) -> Result<(), Vec<Error>> {
        let errors = Vec::new();
        let mut checker = Checker { ask, errors };
        checker.check(self.type_name, &self.elements, self.type_name, false);
        match checker.errors.is_empty() {
            true => Ok(()),
            false => Err(checker.errors),
        }
    }
}

type Ask<'a> = &'a mut dyn FnMut(&Question) -> Answer;

struct Checker<'a> {
    /// `None` leaves out the codes R4 doesn't list.
    ask: Option<Ask<'a>>,
    errors: Vec<Error>,
}

impl Checker<'_> {
    /// `type_name` as in the metadata, such as `Patient.contact`.
    /// `in_wrong_concept` if they are in a CodeableConcept that is already `INVALID_CODE`.
    fn check(&mut self, type_name: &str, elements: &[Element], path: &str, in_wrong_concept: bool) {
        let definitions = meta::find(type_name).map_or(&[][..], |t| &t.elements);
        let required = definitions.iter().filter(|d| d.is_required);
        let mut required: Vec<_> = required.map(|d| d.name).collect();
        required.dedup(); // A choice has a definition for each of its types.
        for name in required {
            if !elements.iter().any(|e| e.definition.name == name) {
                let path = format!("{path}.{name}");
                self.errors.push(error(
                    Category::MissingElement,
                    &path,
                    "required, but missing",
                ));
            }
        }
        for items in elements.chunk_by(|a, b| a.definition.name == b.definition.name) {
            for (i, item) in items.iter().enumerate() {
                let definition = item.definition;
                let path = match definition.repeats {
                    true => format!("{path}.{}[{i}]", definition.name),
                    false => format!("{path}.{}", definition.name),
                };
                if let Err(why) = check_reference(item) {
                    self.errors
                        .push(error(Category::InvalidReference, &path, &why));
                }
                let in_value_set = self.in_value_set(item);
                let is_wrong = matches!(in_value_set, Answer::Invalid(_));
                self.report(in_value_set, &path);
                let in_system = self.in_system(item);
                if !in_wrong_concept {
                    self.report(in_system, &path);
                }
                let halves = [
                    (definition.type_name, &item.value),
                    ("Element", &item.metadata),
                ];
                for (type_name, half) in halves {
                    match half {
                        Some(Value::Complex(inside)) => {
                            self.check(type_name, inside, &path, is_wrong)
                        }
                        Some(Value::Resource(r)) => {
                            self.check(r.type_name, &r.elements, &path, false)
                        }
                        Some(Value::Primitive(_) | Value::Null) | None => {}
                    }
                }
            }
        }
    }

    fn report(&mut self, answer: Answer, path: &str) {
        let (category, why) = match answer {
            Answer::Valid => return,
            Answer::Invalid(why) => (Category::InvalidCode, why),
            Answer::Unknown => (
                Category::UncheckedCode,
                "nobody could tell if the code is right".into(),
            ),
        };
        self.errors.push(error(category, path, &why));
    }

    /// Whether its code is in its value set, if it has one.
    fn in_value_set(&mut self, item: &Element) -> Answer {
        let mut allowed = item.definition.allowed.split('|');
        let name = allowed.next().unwrap_or_default();
        let answer = match (meta::value_set(name), &mut self.ask) {
            (Some(set @ ValueSet { url: None, .. }), _) => has_listed_code(item, set),
            (
                Some(ValueSet {
                    url: Some(url),
                    systems,
                }),
                Some(ask),
            ) => {
                let system = systems.first().and_then(|s| s.first());
                return match item.type_name {
                    "code" if allowed.any(|code| item.text().is_some_and(|t| t == code)) => {
                        Answer::Valid
                    }
                    "code" => ask_about_code(item, url, system, ask),
                    _ => ask_about_concept(item, url, ask),
                };
            }
            _ => true,
        };
        match answer {
            true => Answer::Valid,
            false => Answer::Invalid(format!("not in the value set {name}")),
        }
    }

    /// Whether the code of a Coding or Quantity is in its code system. It doesn't ask about a code R4 lists.
    fn in_system(&mut self, item: &Element) -> Answer {
        // `ValueSet.expansion.contains` has a system and a code too, but is neither.
        let Some(ask) = self
            .ask
            .as_mut()
            .filter(|_| item.type_name != "BackboneElement")
        else {
            return Answer::Valid;
        };
        Question::about(item, None)
            .filter(|q| !meta::lists(&q.system, &q.code))
            .map_or(Answer::Valid, |question| ask(&question))
    }
}

/// `system` is the one its value set names, as a `code` has none.
fn ask_about_code(item: &Element, url: &str, system: Option<&&str>, ask: Ask) -> Answer {
    let Some(code) = item.text() else {
        return Answer::Valid; // With only an extension, there is no code to check.
    };
    // R4 names the system of every such value set.
    system.map_or(Answer::Unknown, |system| {
        ask(&Question {
            value_set: Some(url.into()),
            system: (*system).into(),
            version: None,
            code: code.into(),
        })
    })
}

/// One coding of the value set is enough, but it asks about each, so that no question depends on an answer.
fn ask_about_concept(item: &Element, url: &str, ask: Ask) -> Answer {
    let codings = item.all("coding");
    let questions = codings.filter_map(|c| Question::about(c, Some(url)));
    let answers: Vec<_> = questions.map(|q| ask(&q)).collect();
    let mut best = [Answer::Valid, Answer::Unknown].into_iter();
    best.find(|a| answers.contains(a))
        .unwrap_or_else(|| Answer::Invalid(format!("no code of the value set {url}")))
}

/// "When the type is provided directly, it SHALL agree with the type determined by resolving the resource":
/// https://hl7.org/fhir/R4/references.html#Reference
fn check_reference(item: &Element) -> Result<(), String> {
    if item.type_name != "Reference" {
        return Ok(());
    }
    let text = |name| item.get(name).and_then(Element::text);
    let (reference, stated) = (text("reference"), text("type"));
    let implied = reference.as_deref().and_then(type_in);
    if let (Some(implied), Some(stated)) = (implied, &stated)
        && implied != stated
    {
        return Err(format!("the reference is to a {implied}, not a {stated}"));
    }
    let allowed = item.definition.allowed;
    match implied.or(stated.as_deref()) {
        Some(name) if !allowed.is_empty() && !allowed.split('|').any(|a| a == name) => {
            Err(format!("{name} is not allowed, only {allowed}"))
        }
        _ => Ok(()),
    }
}

/// `Patient` in `Patient/1`, `http://example.org/fhir/Patient/1/_history/2` or `Patient?identifier=1`:
/// https://hl7.org/fhir/R4/references.html#literal and https://hl7.org/fhir/R4/http.html#trules
fn type_in(reference: &str) -> Option<&str> {
    let (path, is_search) = match reference.split_once('?') {
        Some((path, _)) => (path, true),
        None => (reference, false),
    };
    let parts: Vec<_> = path.split('/').collect();
    let (base, name) = match parts.as_slice() {
        [base @ .., name] if is_search => (base, name),
        [base @ .., name, _, "_history", _] | [base @ .., name, _] => (base, name),
        _ => return None,
    };
    let is_server = matches!(base, [] | ["http:" | "https:", "", _, ..]);
    (is_server && find_resource(name, "").is_ok()).then_some(name)
}

/// Whether its code is in its value set, which R4 lists.
/// Of a CodeableConcept, "one of the Coding values SHALL be from the specified value set":
/// https://hl7.org/fhir/R4/terminologies.html#required
fn has_listed_code(item: &Element, value_set: &ValueSet) -> bool {
    let systems = &value_set.systems;
    let has = |words: &[&str], code: &str| words.iter().skip(1).any(|c| *c == code);
    match item.type_name {
        // With only an extension, there is no code to check.
        "code" => item
            .text()
            .is_none_or(|code| systems.iter().any(|s| has(s, &code))),
        _ => item.all("coding").any(|coding| {
            let text = |name| coding.get(name).and_then(Element::text);
            let (Some(system), Some(code)) = (text("system"), text("code")) else {
                return false;
            };
            systems
                .iter()
                .any(|s| s.first() == Some(&&*system) && has(s, &code))
        }),
    }
}
