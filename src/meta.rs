//! Reads `meta/r4.txt`.

use std::{collections::HashMap, sync::LazyLock};

#[derive(Default)]
pub struct Type {
    pub is_resource: bool,
    /// Includes the base type's elements.
    pub elements: Vec<Definition>,
}

/// One line, such as `given 0..* string`.
#[derive(Clone, Debug)]
pub struct Definition {
    pub name: &'static str,
    pub repeats: bool,
    pub type_name: &'static str,
}

/// The type's full name and contents.
pub fn find(type_name: &str) -> Option<(&'static str, &'static Type)> {
    static TYPES: LazyLock<HashMap<&str, Type>> = LazyLock::new(load);
    TYPES.get_key_value(type_name).map(|(name, t)| (*name, t))
}

fn load() -> HashMap<&'static str, Type> {
    let mut types: HashMap<&str, Type> = HashMap::new();
    let mut current = "";
    let lines = include_str!("../meta/r4.txt").lines();
    for line in lines.filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut words = line.split_whitespace();
        let mut next = || words.next().unwrap_or_default();
        let name = next();
        if line.starts_with(' ') {
            let definition = Definition {
                name,
                repeats: next().ends_with('*'),
                type_name: next(),
            };
            types.entry(current).or_default().elements.push(definition);
        } else {
            current = name;
            let base = next();
            let elements = types.get(base).map(|t| t.elements.clone());
            let new = Type {
                is_resource: base == "DomainResource",
                elements: elements.unwrap_or_default(),
            };
            types.insert(name, new);
        }
    }
    types
}
