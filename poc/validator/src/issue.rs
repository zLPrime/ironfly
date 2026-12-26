//! What is wrong, for people and as an OperationOutcome.

use ironfly::{Category, Error, Object, Resource};
use std::fmt;

/// As R4's [`issue-severity`](https://hl7.org/fhir/R4/valueset-issue-severity.html).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// It isn't JSON that can be read.
    Fatal,
    /// It isn't valid R4.
    Error,
    /// It is valid, but likely wrong, or nobody knows.
    Warning,
    /// Such as what wasn't checked.
    Information,
}

/// Something wrong, or not checked. It prints on one line.
#[derive(Clone, Debug)]
pub struct Issue {
    /// How bad it is.
    pub severity: Severity,
    /// Ironfly's category, such as `INVALID_CODE`, or the name of R4's rule, such as `pat-1`.
    pub id: String,
    /// Such as `Patient.name[0].given[1]`. Empty if the whole text is wrong.
    pub path: String,
    /// From 1.
    pub line: usize,
    /// In characters, from 1. The start of the value.
    pub column: usize,
    /// For people.
    pub text: String,
    /// As R4's [`issue-type`](https://hl7.org/fhir/R4/valueset-issue-type.html).
    pub(crate) code: &'static str,
}

impl Issue {
    /// Whether the resource isn't valid.
    pub fn is_error(&self) -> bool {
        matches!(self.severity, Severity::Fatal | Severity::Error)
    }

    pub(crate) fn new(
        severity: Severity,
        code: &'static str,
        id: &str,
        path: &str,
        text: String,
    ) -> Issue {
        let (id, path) = (id.into(), path.into());
        Issue {
            severity,
            id,
            path,
            line: 1,
            column: 1,
            text,
            code,
        }
    }

    pub(crate) fn information(id: &str, path: &str, text: String) -> Issue {
        Issue::new(Severity::Information, "informational", id, path, text)
    }
}

impl From<Error> for Issue {
    fn from(error: Error) -> Issue {
        let (severity, code) = match error.category {
            Category::MalformedJson | Category::DuplicateKey => (Severity::Fatal, "structure"),
            Category::TooLarge => (Severity::Fatal, "too-long"),
            Category::MissingResourceType
            | Category::UnknownResource
            | Category::UnknownElement
            | Category::InvalidType
            | Category::EmptyElement
            | Category::InvalidChoice
            | Category::MultipleChoices
            | Category::InvalidCardinality
            | Category::MetadataMismatch
            | Category::InvalidPath => (Severity::Error, "structure"),
            Category::InvalidPrimitive | Category::InvalidReference => (Severity::Error, "value"),
            Category::InvalidExtension => (Severity::Error, "extension"),
            Category::MissingElement => (Severity::Error, "required"),
            Category::InvalidCode => (Severity::Error, "code-invalid"),
            Category::UncheckedCode => (Severity::Warning, "not-found"),
        };
        Issue::new(
            severity,
            code,
            &error.category.to_string(),
            &error.path,
            error.message,
        )
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Severity::Fatal => "fatal",
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Information => "information",
        })
    }
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} {} ", self.severity, self.id)?;
        if !self.path.is_empty() {
            write!(f, "{} ", self.path)?;
        }
        write!(
            f,
            "(line {}, column {}): {}",
            self.line, self.column, self.text
        )
    }
}

/// An OperationOutcome, with the extensions of the HL7 validator for the line, the column and the id.
pub fn outcome(issues: &[Issue]) -> String {
    let extension = |name: &str, value: &str, input: ironfly::Input| {
        let url = format!("http://hl7.org/fhir/StructureDefinition/operationoutcome-{name}");
        Object::new().with("url", url).with(value, input)
    };
    let number = |n: usize| i32::try_from(n).unwrap_or(i32::MAX).into();
    let issues = issues.iter().map(|issue| {
        let extensions = vec![
            extension("issue-line", "valueInteger", number(issue.line)),
            extension("issue-col", "valueInteger", number(issue.column)),
            extension("message-id", "valueCode", issue.id.as_str().into()),
        ];
        let object = Object::new()
            .with("extension", extensions)
            .with("severity", issue.severity.to_string())
            .with("code", issue.code)
            .with("details", Object::new().with("text", issue.text.as_str()));
        match issue.path.is_empty() {
            true => object,
            // In FHIRPath, `value[x]` is `value`.
            false => object.with("expression", vec![issue.path.replace("[x]", "")]),
        }
    });
    let issues = Object::new().with("issue", issues.collect::<Vec<_>>());
    match Resource::from_object("OperationOutcome", issues) {
        Ok(outcome) => outcome.to_json(),
        // Each part is valid, as the tests check.
        Err(errors) => format!("{errors:?}"),
    }
}
