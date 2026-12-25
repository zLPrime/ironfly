//! Reads the rules. Whatever it doesn't know is an error, as ignoring it would leak what it hides.

use crate::{
    json::{self, Json, Kind},
    lines,
    path::Path,
};

/// Rules that say what to remove, such as `{"fhirPathRules":[{"path":"Patient.name","method":"redact"}]}`.
pub struct Rules {
    pub(crate) rules: Vec<Rule>,
}

pub(crate) struct Rule {
    pub path: Path,
    pub method: Method,
}

pub(crate) enum Method {
    Keep,
    Redact,
}

impl Rules {
    /// Reads them from JSON, or gives every mistake in them.
    ///
    /// ```
    /// let rules = r#"{"fhirPathRules":[{"path":"Patient.name","method":"encrypt"}]}"#;
    /// let errors = ironfly_anonymizer::Rules::new(rules).err().unwrap();
    /// assert_eq!(errors, ["fhirPathRules[0]: method encrypt isn't supported"]);
    /// ```
    pub fn new(json: &str) -> Result<Rules, Vec<String>> {
        // Microsoft's own files start with a byte order mark. A parser may ignore it:
        // https://www.rfc-editor.org/rfc/rfc8259#section-8.1
        let json = json.strip_prefix('\u{feff}').unwrap_or(json);
        let json = json::read(json).map_err(|e| lines(vec![e]))?;
        let Kind::Object(fields) = &json.kind else {
            return Err(vec!["the rules aren't an object".into()]);
        };
        let mut rules = Rules { rules: Vec::new() };
        let mut errors = Vec::new();
        if !fields.iter().any(|(name, _)| name == "fhirPathRules") {
            errors.push("no fhirPathRules".into());
        }
        for (name, value) in fields {
            match (name.as_str(), &value.kind) {
                ("fhirVersion", Kind::String(version))
                    if ["", "R4"].contains(&version.as_str()) => {}
                ("fhirVersion", _) => {
                    errors.push(format!(
                        "fhirVersion: {} isn't supported, only R4",
                        shown(value)
                    ));
                }
                ("fhirPathRules", Kind::Array(items)) => {
                    for (i, item) in items.iter().enumerate() {
                        match rule(item) {
                            Ok(rule) => rules.rules.push(rule),
                            Err(why) => errors.push(format!("fhirPathRules[{i}]{why}")),
                        }
                    }
                }
                ("fhirPathRules", _) => errors.push("fhirPathRules isn't an array".into()),
                _ => errors.push(format!("{name} isn't supported")),
            }
        }
        match errors.is_empty() {
            true => Ok(rules),
            false => Err(errors),
        }
    }
}

fn rule(json: &Json) -> Result<Rule, String> {
    let Kind::Object(fields) = &json.kind else {
        return Err(" isn't an object".into());
    };
    let get = |name: &str| {
        fields
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, value)| value)
    };
    let text = |name: &str| match get(name).map(|value| &value.kind) {
        Some(Kind::String(text)) => Ok(text),
        Some(_) => Err(format!(": {name} isn't text")),
        None => Err(format!(": no {name}")),
    };
    let (path, method) = (text("path")?, text("method")?);
    let (method, settings): (_, &[&str]) = match method.to_ascii_lowercase().as_str() {
        "keep" => (Method::Keep, &[]),
        "redact" => (Method::Redact, &[]),
        _ => return Err(format!(": method {method} isn't supported")),
    };
    for (name, _) in fields {
        if !["path", "method"].contains(&name.as_str()) && !settings.contains(&name.as_str()) {
            return Err(format!(": {name} isn't supported"));
        }
    }
    let path = Path::new(path).ok_or(format!(": path {path} isn't supported"))?;
    Ok(Rule { path, method })
}

fn shown<'a>(json: &'a Json) -> &'a str {
    match &json.kind {
        Kind::String(text) => text,
        _ => json.text,
    }
}
