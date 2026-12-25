//! Reads JSON text, keeping what `serde_json`'s own types would lose: duplicate keys and number text.

use crate::{Category, Error};
use serde_json::{Deserializer, from_str, value::RawValue};
use std::{collections::HashSet, iter};

// Set well above real files: see Limits in docs/spec.md. The caller may be able to set them later.
const MAX_BYTES: usize = 100_000_000;
const MAX_VALUES: usize = 3_000_000;
pub const MAX_DEPTH: usize = 100;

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

pub fn read(text: &str) -> Result<Json<'_>, Error> {
    if text.len() > MAX_BYTES {
        return Err(too_large(format!("over {MAX_BYTES} bytes")));
    }
    let root: &RawValue = from_str(text).map_err(malformed)?;
    build(root.get(), 1, &mut 0)
}

/// `values` counts the values so far.
fn build<'a>(text: &'a str, depth: usize, values: &mut usize) -> Result<Json<'a>, Error> {
    *values += 1;
    if *values > MAX_VALUES {
        return Err(too_large(format!("over {MAX_VALUES} values")));
    }
    if depth > MAX_DEPTH && text.starts_with(['{', '[']) {
        return Err(too_large(format!("nesting over {MAX_DEPTH} levels")));
    }
    let kind = match text.chars().next() {
        Some('{') => {
            let mut keys = HashSet::new();
            let mut fields = Vec::new();
            let mut parts = parts(text);
            while let (Some(key), Some(value)) = (parts.next(), parts.next()) {
                let key = string(key)?;
                if !keys.insert(key.clone()) {
                    return Err(error(
                        Category::DuplicateKey,
                        format!("duplicate key {key}"),
                    ));
                }
                fields.push((key, build(value, depth + 1, values)?));
            }
            Kind::Object(fields)
        }
        Some('[') => {
            let items = parts(text).map(|i| build(i, depth + 1, values));
            Kind::Array(items.collect::<Result<_, _>>()?)
        }
        Some('"') => Kind::String(string(text)?),
        Some('t' | 'f') => Kind::Boolean,
        Some('n') => Kind::Null,
        _ => Kind::Number,
    };
    Ok(Json { text, kind })
}

/// Fails on half a surrogate pair, such as `"\ud83d"`.
fn string(text: &str) -> Result<String, Error> {
    from_str(text).map_err(malformed)
}

/// `{"a": 1, "b": 2}` gives `"a"`, `1`, `"b"` and `2`. The syntax must be valid already.
/// One at a time, so that the limit on values stops `[0,0,0,...]` before a list of them takes memory.
fn parts(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text.get(1..).unwrap_or_default();
    iter::from_fn(move || {
        rest = rest.trim_start_matches([' ', '\t', '\r', '\n', ',', ':']);
        let mut values = Deserializer::from_str(rest).into_iter::<&RawValue>();
        let value = values.next()?.ok()?; // Fails at the closing brace or bracket.
        rest = rest.get(values.byte_offset()..).unwrap_or_default();
        Some(value.get())
    })
}

fn malformed(why: impl ToString) -> Error {
    error(Category::MalformedJson, why)
}

fn too_large(why: String) -> Error {
    error(Category::TooLarge, why)
}

fn error(category: Category, why: impl ToString) -> Error {
    Error {
        category,
        path: String::new(),
        message: why.to_string(),
    }
}
