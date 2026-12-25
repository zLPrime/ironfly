//! Reads the rules. Whatever it doesn't know is an error, as ignoring it would leak what it hides.

use crate::{lines, path::Path};
use ironfly::{Category, Input, Object};
use serde_json::Value;

/// Rules that say what to remove, such as `{"fhirPathRules":[{"path":"Patient.name","method":"redact"}]}`,
/// and their parameters, which `docs/spec.md` describes.
///
/// A rule for `Bundle.entry` doesn't reach the resource in it: that needs its own, such as `nodesByType('HumanName')`.
#[derive(Default)]
pub struct Rules {
    pub(crate) rules: Vec<Rule>,
    /// If a rule can't do its work, give an empty resource instead of an error.
    pub(crate) skips_errors: bool,
    pub(crate) date_shift_key: String,
    pub(crate) crypto_hash_key: String,
    pub(crate) leaves_years: bool,
    pub(crate) leaves_ages: bool,
    pub(crate) leaves_zip_codes: bool,
    pub(crate) restricted_zip_codes: Vec<String>,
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
    Substitute(Value),
    Generalize(Vec<Case>),
}

/// `"$this>=0 and $this<20": "20"`
pub(crate) struct Case {
    /// All must hold.
    conditions: Vec<(Comparison, i32)>,
    pub result: i32,
}

type Comparison = fn(&i32, &i32) -> bool;

impl Rules {
    /// Reads them from JSON, or tells the first mistake.
    ///
    /// ```
    /// let rules = r#"{"fhirPathRules":[{"path":"Patient.name","method":"encrypt"}]}"#;
    /// let error = ironfly_anonymizer::Rules::new(rules).err().unwrap();
    /// assert_eq!(error, r#"{"method":"encrypt","path":"Patient.name"}: method isn't supported"#);
    /// ```
    pub fn new(json: &str) -> Result<Rules, String> {
        // Microsoft's own files start with a byte order mark.
        let json = json.trim_start_matches('\u{feff}');
        // `serde_json` would drop one of two equal keys. Ironfly reports it, before it asks for a resource.
        if let Err(errors) = ironfly::parse(json)
            && errors.iter().any(|e| e.category == Category::DuplicateKey)
        {
            return Err(lines(errors));
        }
        let json: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut rules = Rules::default();
        for (name, value) in json.as_object().ok_or("the rules aren't an object")? {
            match (name.as_str(), value) {
                ("fhirVersion", Value::String(text)) if text.is_empty() || text == "R4" => {}
                ("processingErrors", Value::String(text)) if text == "raise" => {}
                ("processingErrors", Value::String(text)) if text == "skip" => {
                    rules.skips_errors = true;
                }
                ("fhirPathRules", Value::Array(items)) => {
                    for item in items {
                        rules
                            .rules
                            .push(rule(item).map_err(|why| format!("{item}: {why}"))?);
                    }
                }
                ("parameters", Value::Object(fields)) => {
                    for (name, value) in fields {
                        rules.set(name, value)?;
                    }
                }
                _ => return Err(format!("{name}: {value} isn't supported")),
            }
        }
        if rules.rules.is_empty() {
            return Err("no fhirPathRules".into());
        }
        // Without a key, anybody could undo it.
        for rule in &rules.rules {
            match rule.method {
                Method::DateShift if rules.date_shift_key.is_empty() => {
                    return Err("dateShift needs a dateShiftKey".into());
                }
                Method::CryptoHash if rules.crypto_hash_key.is_empty() => {
                    return Err("cryptoHash needs a cryptoHashKey".into());
                }
                _ => {}
            }
        }
        Ok(rules)
    }

    /// Sets a parameter.
    fn set(&mut self, name: &str, value: &Value) -> Result<(), String> {
        match (name, value) {
            ("dateShiftKey", Value::String(key)) => self.date_shift_key = key.clone(),
            ("cryptoHashKey", Value::String(key)) => self.crypto_hash_key = key.clone(),
            ("dateShiftScope", Value::String(scope)) if scope == "resource" => {}
            // Unused, as the method that needs it is an error.
            ("encryptKey", _) => {}
            ("enablePartialDatesForRedact", Value::Bool(is_on)) => self.leaves_years = *is_on,
            ("enablePartialAgesForRedact", Value::Bool(is_on)) => self.leaves_ages = *is_on,
            ("enablePartialZipCodesForRedact", Value::Bool(is_on)) => {
                self.leaves_zip_codes = *is_on
            }
            ("restrictedZipCodeTabulationAreas", Value::Array(codes)) => {
                let codes = codes
                    .iter()
                    .map(|code| code.as_str().map(Into::into))
                    .collect();
                let codes: Option<_> = codes;
                self.restricted_zip_codes = codes.ok_or(format!("{name} isn't a list of text"))?;
            }
            _ => return Err(format!("{name}: {value} isn't supported")),
        }
        Ok(())
    }
}

fn rule(json: &Value) -> Result<Rule, String> {
    let mut fields = json.as_object().cloned().ok_or("not an object")?;
    let mut take = |name: &str| fields.remove(name).ok_or(format!("no {name}"));
    let (path, method) = (take("path")?, take("method")?);
    let method = method.as_str().unwrap_or_default().to_ascii_lowercase();
    let method = match method.as_str() {
        "keep" => Method::Keep,
        "redact" => Method::Redact,
        "dateshift" => Method::DateShift,
        "cryptohash" => Method::CryptoHash,
        "substitute" => Method::Substitute(take("replaceWith")?),
        "generalize" => {
            let cases = take("cases")?;
            let cases = cases
                .as_object()
                .map(|cases| cases.iter().map(|(when, then)| case(when, then)));
            let cases = cases.and_then(Iterator::collect::<Option<_>>);
            Method::Generalize(cases.ok_or("cases aren't supported")?)
        }
        _ => return Err("method isn't supported".into()),
    };
    if let Some(name) = fields.keys().next() {
        return Err(format!("{name} isn't supported"));
    }
    let path = path
        .as_str()
        .and_then(Path::new)
        .ok_or("path isn't supported")?;
    Ok(Rule { path, method })
}

/// `None` if it isn't supported.
fn case(when: &str, then: &Value) -> Option<Case> {
    let condition = |text: &str| {
        let text = text.trim().strip_prefix("$this")?.trim();
        let (sign, limit) = text.split_at_checked(text.find(|c| !"<>=".contains(c))?)?;
        let comparison: Comparison = match sign {
            ">=" => i32::ge,
            "<=" => i32::le,
            ">" => i32::gt,
            "<" => i32::lt,
            _ => return None,
        };
        Some((comparison, limit.trim().parse().ok()?))
    };
    let conditions = when.split(" and ").map(condition).collect::<Option<_>>()?;
    let result = then.as_str()?.parse().ok()?;
    Some(Case { conditions, result })
}

impl Case {
    pub fn holds(&self, value: i32) -> bool {
        self.conditions
            .iter()
            .all(|(compare, limit)| compare(&value, limit))
    }
}

/// A `replaceWith` as Ironfly takes it.
pub(crate) fn input(json: &Value) -> Result<Input, String> {
    Ok(match json {
        Value::String(text) => text.as_str().into(),
        Value::Bool(value) => (*value).into(),
        Value::Array(items) => items
            .iter()
            .map(input)
            .collect::<Result<Vec<_>, _>>()?
            .into(),
        Value::Object(fields) => {
            let mut object = Object::new();
            for (name, value) in fields {
                object = object.with(name, input(value)?);
            }
            object.into()
        }
        // `serde_json` turns 75.50 into 75.5.
        Value::Number(number) => match number.as_i64().map(i32::try_from) {
            Some(Ok(number)) => number.into(),
            _ => return Err(format!("replaceWith: write {number} in quotes")),
        },
        Value::Null => return Err("replaceWith can't have null".into()),
    })
}
