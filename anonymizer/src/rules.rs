//! Reads the rules. Whatever it doesn't know is an error, as ignoring it would leak what it hides.

use crate::{
    json::{self, Json, Kind},
    lines,
    path::Path,
};

/// Rules that say what to remove, such as `{"fhirPathRules":[{"path":"Patient.name","method":"redact"}]}`.
pub struct Rules {
    pub(crate) rules: Vec<Rule>,
    pub(crate) parameters: Parameters,
}

pub(crate) struct Rule {
    pub path: Path,
    pub method: Method,
}

pub(crate) enum Method {
    Keep,
    Redact,
    DateShift,
}

/// See `docs/spec.md`.
#[derive(Default)]
pub(crate) struct Parameters {
    pub date_shift_key: String,
    pub leaves_years: bool,
    pub leaves_ages: bool,
    pub leaves_zip_codes: bool,
    pub restricted_zip_codes: Vec<String>,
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
        let mut rules = Rules {
            rules: Vec::new(),
            parameters: Parameters::default(),
        };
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
                ("parameters", Kind::Object(fields)) => {
                    for (name, value) in fields {
                        if let Err(why) = rules.parameters.set(name, value) {
                            errors.push(format!("parameters: {name} {why}"));
                        }
                    }
                }
                ("parameters", _) => errors.push("parameters isn't an object".into()),
                _ => errors.push(format!("{name} isn't supported")),
            }
        }
        // Without one, anybody could undo it.
        let shifts = |rule: &Rule| matches!(rule.method, Method::DateShift);
        if errors.is_empty()
            && rules.parameters.date_shift_key.is_empty()
            && rules.rules.iter().any(shifts)
        {
            errors.push("parameters: dateShift needs a dateShiftKey".into());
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
        "dateshift" => (Method::DateShift, &[]),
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

impl Parameters {
    fn set(&mut self, name: &str, value: &Json) -> Result<(), String> {
        let text = |json: &Json| match &json.kind {
            Kind::String(text) => Some(text.clone()),
            _ => None,
        };
        let boolean = || match value.kind {
            Kind::Boolean => Ok(value.text == "true"),
            _ => Err("isn't true or false"),
        };
        match name {
            "dateShiftKey" => self.date_shift_key = text(value).ok_or("isn't text")?,
            "dateShiftScope" if shown(value) == "resource" => {}
            "dateShiftScope" => {
                return Err(format!("{} isn't supported, only resource", shown(value)));
            }
            // Unused, as the method `encrypt` is an error.
            "encryptKey" => {}
            "enablePartialDatesForRedact" => self.leaves_years = boolean()?,
            "enablePartialAgesForRedact" => self.leaves_ages = boolean()?,
            "enablePartialZipCodesForRedact" => self.leaves_zip_codes = boolean()?,
            "restrictedZipCodeTabulationAreas" => {
                let codes = match &value.kind {
                    Kind::Array(items) => items.iter().map(text).collect(),
                    _ => None,
                };
                self.restricted_zip_codes = codes.ok_or("isn't an array of text")?;
            }
            _ => return Err("isn't supported".into()),
        }
        Ok(())
    }
}

fn shown<'a>(json: &'a Json) -> &'a str {
    match &json.kind {
        Kind::String(text) => text,
        _ => json.text,
    }
}
