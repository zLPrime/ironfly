//! Reads JSON text, keeping what `serde_json`'s own types would lose: duplicate keys and number text.

use serde_json::{Deserializer, from_str, value::RawValue};
use std::collections::HashSet;

const MAX_DEPTH: usize = 100;

pub struct Json<'a> {
    pub text: &'a str,
    pub kind: Kind<'a>,
}

pub enum Kind<'a> {
    Null,
    Boolean,
    Number,
    String(String),
    Array(Vec<Json<'a>>),
    Object(Vec<(String, Json<'a>)>),
}

pub fn read(text: &str) -> Result<Json<'_>, String> {
    let root: &RawValue = from_str(text).map_err(|e| e.to_string())?;
    build(root.get(), 1)
}

fn build(text: &str, depth: usize) -> Result<Json<'_>, String> {
    if depth > MAX_DEPTH && text.starts_with(['{', '[']) {
        return Err(format!("nesting over {MAX_DEPTH} levels"));
    }
    let kind = match text.chars().next() {
        Some('{') => {
            let mut keys = HashSet::new();
            let mut fields = Vec::new();
            for [key, value] in parts(text).as_chunks().0 {
                let key = string(key)?;
                if !keys.insert(key.clone()) {
                    return Err(format!("duplicate key {key}"));
                }
                fields.push((key, build(value, depth + 1)?));
            }
            Kind::Object(fields)
        }
        Some('[') => {
            let items = parts(text).into_iter();
            Kind::Array(
                items
                    .map(|i| build(i, depth + 1))
                    .collect::<Result<_, _>>()?,
            )
        }
        Some('"') => Kind::String(string(text)?),
        Some('t' | 'f') => Kind::Boolean,
        Some('n') => Kind::Null,
        _ => Kind::Number,
    };
    Ok(Json { text, kind })
}

/// Fails on half a surrogate pair, such as `"\ud83d"`.
fn string(text: &str) -> Result<String, String> {
    from_str(text).map_err(|e| e.to_string())
}

/// `{"a": 1, "b": 2}` gives `"a"`, `1`, `"b"` and `2`. The syntax must be valid already.
fn parts(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = text.get(1..).unwrap_or_default();
    loop {
        rest = rest.trim_start_matches([' ', '\t', '\r', '\n', ',', ':']);
        let mut values = Deserializer::from_str(rest).into_iter::<&RawValue>();
        let Some(Ok(value)) = values.next() else {
            return parts; // The closing brace or bracket.
        };
        parts.push(value.get());
        rest = rest.get(values.byte_offset()..).unwrap_or_default();
    }
}
