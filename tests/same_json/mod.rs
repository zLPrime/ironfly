//! Compares JSON, for `tests/corpus.rs` and the fuzz target.

use serde_json::{from_str, value::RawValue};
use std::collections::BTreeMap;

/// Ignores property order and whitespace, but not number text.
pub fn same_json(a: &str, b: &str) -> bool {
    type Object<'a> = BTreeMap<String, &'a RawValue>;
    if let (Ok(a), Ok(b)) = (from_str::<Object>(a), from_str::<Object>(b)) {
        return a.len() == b.len()
            && a.iter()
                .all(|(key, a)| b.get(key).is_some_and(|b| same_json(a.get(), b.get())));
    }
    if let (Ok(a), Ok(b)) = (from_str::<Vec<&RawValue>>(a), from_str::<Vec<&RawValue>>(b)) {
        return a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_json(a.get(), b.get()));
    }
    if let (Ok(a), Ok(b)) = (from_str::<String>(a), from_str::<String>(b)) {
        return a == b;
    }
    a == b
}
