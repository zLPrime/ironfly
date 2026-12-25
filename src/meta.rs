//! Reads `meta/r4.txt`.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

/// Each type, then each value set, which starts with a `(`.
const R4: &str = include_str!("../meta/r4.txt");

#[derive(Default)]
pub struct Type {
    /// Such as `HumanName`, or `BackboneElement` for a type nested in a resource.
    pub shown_name: &'static str,
    pub is_resource: bool,
    /// Such as DomainResource, which is only a base for others.
    pub is_abstract: bool,
    /// Includes the base type's elements.
    pub elements: Vec<Definition>,
}

/// One line, such as `given 0..* string`. A choice has one for each of its types.
#[derive(Clone, Debug)]
pub struct Definition {
    /// Such as `given` or `value[x]`.
    pub name: &'static str,
    /// Such as `given` or `valueDateTime`.
    pub json_name: String,
    /// Such as `_given`, for primitive types only.
    pub metadata_name: Option<String>,
    pub repeats: bool,
    /// Its minimum is 1.
    pub is_required: bool,
    pub type_name: &'static str,
    /// Such as `Patient|Group` in `Reference(Patient|Group)`, or a value set as in `code(administrative-gender)`.
    /// Codes after it are allowed too, as in `code(mimetypes|xml|json|ttl)`. Or empty.
    pub allowed: &'static str,
}

pub fn find(type_name: &str) -> Option<&'static Type> {
    static TYPES: LazyLock<HashMap<&str, Type>> = LazyLock::new(load);
    TYPES.get(type_name)
}

/// Whose codes an element must have.
pub struct ValueSet {
    /// Only if R4 doesn't list its codes, such as `http://hl7.org/fhir/ValueSet/mimetypes`.
    pub url: Option<&'static str>,
    /// The URL of each code system, then its codes, if R4 lists them.
    pub systems: Vec<Vec<&'static str>>,
}

/// By its name, such as `administrative-gender`.
pub fn value_set(name: &str) -> Option<&'static ValueSet> {
    static VALUE_SETS: LazyLock<HashMap<&str, ValueSet>> = LazyLock::new(load_value_sets);
    VALUE_SETS.get(name)
}

/// Whether a value set lists this code of this code system, given by its URL.
pub fn lists(system: &str, code: &str) -> bool {
    static CODES: LazyLock<HashSet<(&str, &str)>> = LazyLock::new(|| {
        let mut all = HashSet::new();
        for words in load_value_sets().into_values().flat_map(|v| v.systems) {
            if let Some((system, codes)) = words.split_first() {
                all.extend(codes.iter().map(|code| (*system, *code)));
            }
        }
        all
    });
    CODES.contains(&(system, code))
}

fn load_value_sets() -> HashMap<&'static str, ValueSet> {
    let mut value_sets: HashMap<&str, ValueSet> = HashMap::new();
    let mut current = "";
    for line in R4.lines().skip_while(|l| !l.starts_with('(')) {
        if line.starts_with(' ') {
            if let Some(value_set) = value_sets.get_mut(current) {
                value_set.systems.push(line.split_whitespace().collect());
            }
        } else if let Some((name, url)) = line.trim_start_matches('(').split_once(')') {
            current = name;
            let url = Some(url.trim()).filter(|u| !u.is_empty());
            let systems = Vec::new();
            value_sets.insert(name, ValueSet { url, systems });
        }
    }
    value_sets
}

/// `typed/build.rs` calls it too.
pub fn load() -> HashMap<&'static str, Type> {
    let mut types: HashMap<&str, Type> = HashMap::new();
    let mut current = "";
    let lines = R4.lines().take_while(|l| !l.starts_with('('));
    for line in lines.filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut words = line.split_whitespace();
        let mut next = || words.next().unwrap_or_default();
        let name = next();
        if line.starts_with(' ') {
            let count = next();
            let (name, can_have_metadata) = match name.strip_prefix('@') {
                Some(name) => (name, false),
                None => (name, true),
            };
            let definitions = words.map(|word| {
                let limited = word.strip_suffix(')').and_then(|w| w.split_once('('));
                let (type_name, allowed) = limited.unwrap_or((word, ""));
                let json_name = json_name(name, type_name);
                let is_primitive = type_name.starts_with(char::is_lowercase);
                Definition {
                    name,
                    metadata_name: (is_primitive && can_have_metadata)
                        .then(|| format!("_{json_name}")),
                    json_name,
                    repeats: count.ends_with('*'),
                    is_required: !count.starts_with('0'),
                    type_name,
                    allowed,
                }
            });
            let current = types.entry(current).or_default();
            current.elements.extend(definitions);
        } else {
            current = name;
            let is_abstract = line.ends_with(" abstract");
            let base_name = Some(next()).filter(|word| *word != "abstract");
            let base = base_name.and_then(|b| types.get(b));
            let new = Type {
                shown_name: base_name.filter(|_| name.contains('.')).unwrap_or(name),
                is_abstract,
                // Every resource is based on Resource: https://hl7.org/fhir/R4/resource.html
                is_resource: name == "Resource" || base.is_some_and(|t| t.is_resource),
                elements: base.map(|t| t.elements.clone()).unwrap_or_default(),
            };
            types.insert(name, new);
        }
    }
    types
}

/// `value[x]` as a `dateTime` is `valueDateTime`.
fn json_name(name: &str, type_name: &str) -> String {
    let mut letters = type_name.chars();
    match (name.strip_suffix("[x]"), letters.next()) {
        (Some(prefix), Some(first)) => {
            format!("{prefix}{}{}", first.to_ascii_uppercase(), letters.as_str())
        }
        _ => name.into(),
    }
}
