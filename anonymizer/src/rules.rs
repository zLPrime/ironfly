//! Reads the rules. Whatever it doesn't know is an error, as ignoring it would leak what it hides.

use crate::{
    generalize::Case,
    json::{self, Json, Kind},
    lines,
    path::Path,
};

/// Rules that say what to remove, such as `{"fhirPathRules":[{"path":"Patient.name","method":"redact"}]}`.
pub struct Rules {
    pub(crate) rules: Vec<Rule>,
    pub(crate) parameters: Parameters,
    /// If a rule can't do its work, give an empty resource instead of an error.
    pub(crate) skips_errors: bool,
}

pub(crate) struct Rule {
    pub path: Path,
    pub method: Method,
}

pub(crate) enum Method {
    Keep,
    Redact,
    DateShift,
    CryptoHash,
    /// The JSON of the new value.
    Substitute(String),
    Generalize {
        cases: Vec<Case>,
        keeps_others: bool,
    },
}

/// See `docs/spec.md`.
#[derive(Default)]
pub(crate) struct Parameters {
    pub date_shift_key: String,
    pub crypto_hash_key: String,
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
            skips_errors: false,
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
                ("processingErrors", Kind::String(text)) if text == "raise" => {}
                ("processingErrors", Kind::String(text)) if text == "skip" => {
                    rules.skips_errors = true;
                }
                ("processingErrors", _) => {
                    errors.push("processingErrors isn't raise or skip".into());
                }
                ("parameters", _) => errors.push("parameters isn't an object".into()),
                _ => errors.push(format!("{name} isn't supported")),
            }
        }
        // Without one, anybody could undo it.
        if errors.is_empty() {
            let has = |is: fn(&Method) -> bool| rules.rules.iter().any(|rule| is(&rule.method));
            let Parameters {
                date_shift_key,
                crypto_hash_key,
                ..
            } = &rules.parameters;
            for (method, key, is_used) in [
                (
                    "dateShift",
                    date_shift_key,
                    has(|m| matches!(m, Method::DateShift)),
                ),
                (
                    "cryptoHash",
                    crypto_hash_key,
                    has(|m| matches!(m, Method::CryptoHash)),
                ),
            ] {
                if is_used && key.is_empty() {
                    errors.push(format!("parameters: {method} needs a {method}Key"));
                }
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
        "dateshift" => (Method::DateShift, &[]),
        "cryptohash" => (Method::CryptoHash, &[]),
        "substitute" => {
            let new = get("replaceWith").ok_or(": no replaceWith")?;
            (Method::Substitute(new.text.into()), &["replaceWith"])
        }
        "generalize" => {
            let cases = cases(get("cases").ok_or(": no cases")?)?;
            let others =
                get("otherValues").map_or("redact".into(), |o| shown(o).to_ascii_lowercase());
            if !["redact", "keep"].contains(&others.as_str()) {
                return Err(": otherValues isn't redact or keep".into());
            }
            let keeps_others = others == "keep";
            (
                Method::Generalize {
                    cases,
                    keeps_others,
                },
                &["cases", "otherValues"],
            )
        }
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

fn cases(json: &Json) -> Result<Vec<Case>, String> {
    let Kind::Object(fields) = &json.kind else {
        return Err(": cases isn't an object".into());
    };
    let case = |(when, then): &(String, Json)| {
        let then = shown(then);
        let result = then
            .parse()
            .map_err(|_| format!(": case {when} gives {then}, which isn't an integer"))?;
        Case::new(when, result).ok_or(format!(": case {when} isn't supported"))
    };
    fields.iter().map(case).collect()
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
            "cryptoHashKey" => self.crypto_hash_key = text(value).ok_or("isn't text")?,
            // Unused, as the method that needs it is an error.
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
