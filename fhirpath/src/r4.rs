//! What `ironfly`'s API doesn't tell about R4, from its metadata.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

struct R4 {
    /// Each type with the one it is based on, and whether it is abstract. Not the primitive ones.
    types: HashMap<&'static str, (Option<&'static str>, bool)>,
    primitives: HashSet<&'static str>,
    /// Of elements, such as `given`, and `value` for `value[x]`.
    names: HashSet<&'static str>,
}

static R4: LazyLock<R4> = LazyLock::new(|| {
    let (mut types, mut names, mut used) = (HashMap::new(), HashSet::new(), HashSet::new());
    let lines = include_str!("../../meta/r4.txt").lines();
    // Then come the value sets.
    let lines = lines.take_while(|line| !line.starts_with('('));
    for line in lines.filter(|line| !line.starts_with('#')) {
        let mut words = line.split_whitespace();
        let Some(name) = words.next() else { continue };
        if line.starts_with(' ') {
            // `@url  1..1  uri`, `author[x]  0..1  Reference(Practitioner|Patient) string`
            let name = name.strip_prefix('@').unwrap_or(name);
            names.insert(name.strip_suffix("[x]").unwrap_or(name));
            used.extend(words.skip(1).filter_map(|word| word.split('(').next()));
        } else if !name.contains('.') {
            // `Patient  DomainResource`, `Resource  abstract`
            let is_abstract = line.ends_with(" abstract");
            let base = words.next().filter(|base| *base != "abstract");
            types.insert(name, (base, is_abstract));
        }
    }
    // The rest are nested types, such as `Patient.contact`.
    used.retain(|name| !types.contains_key(name) && !name.contains('.'));
    R4 {
        types,
        primitives: used,
        names,
    }
});

/// Whether any type has an element of this name.
pub fn has_element(name: &str) -> bool {
    R4.names.contains(name)
}

pub fn is_primitive(name: &str) -> bool {
    R4.primitives.contains(name)
}

/// Whether this type is abstract, or `None` without such a type.
pub fn is_abstract(name: &str) -> Option<bool> {
    let known = R4.types.get(name).map(|(_, is_abstract)| *is_abstract);
    known.or(is_primitive(name).then_some(false))
}

/// Whether `name` is `base`, or based on it, as an `Age` is a `Quantity`.
pub fn is_a(name: &str, base: &str) -> bool {
    let mut name = Some(name);
    while let Some(n) = name {
        if n == base {
            return true;
        }
        name = R4.types.get(n).and_then(|(base, _)| *base);
    }
    false
}
