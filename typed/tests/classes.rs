//! Compares the classes that `build.rs` wrote with `meta/r4.txt`.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

const CLASSES: &str = include_str!(concat!(env!("OUT_DIR"), "/classes.rs"));

#[derive(Clone, Default)]
struct Type {
    /// Such as `birthDate` and `deceased[x]`.
    names: Vec<String>,
    /// Such as `birthDate`, `deceasedBoolean` and `deceasedDateTime`.
    json_names: Vec<String>,
    is_abstract: bool,
}

fn r4() -> BTreeMap<&'static str, Type> {
    let mut types: BTreeMap<&str, Type> = BTreeMap::new();
    let lines = include_str!("../../meta/r4.txt").lines();
    let mut current = "";
    for line in lines
        .take_while(|l| !l.starts_with('(')) // Value sets, which have no class.
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let words: Vec<_> = line.split_whitespace().collect();
        let name = words.first().unwrap().trim_start_matches('@');
        if line.starts_with(' ') {
            let t = types.get_mut(current).unwrap();
            t.names.push(name.into());
            match name.strip_suffix("[x]") {
                Some(base) => t.json_names.extend(words.iter().skip(2).map(|word| {
                    // Without what is allowed, as in `Reference(Patient|Group)`.
                    let (first, rest) = word.split('(').next().unwrap().split_at(1);
                    format!("{base}{}{rest}", first.to_uppercase())
                })),
                None => t.json_names.push(name.into()),
            }
        } else {
            current = name;
            let base = words.get(1).and_then(|base| types.get(base));
            let mut t = base.cloned().unwrap_or_default();
            t.is_abstract = line.ends_with(" abstract");
            types.insert(name, t);
        }
    }
    types
}

/// The names that follow one of `starts` in the code.
fn names<'a>(code: &'a str, starts: &[&str]) -> Vec<&'a str> {
    let after = |(i, _)| {
        let code = code.get(i..)?;
        let name = starts.iter().find_map(|start| code.strip_prefix(start))?;
        Some(name.split_once('"')?.0)
    };
    code.match_indices("self").filter_map(after).collect()
}

/// They are in the order of their names, so the file is the same each time.
#[test]
fn each_type_has_a_class_with_every_element() {
    let mut classes = CLASSES.split("/// R4's `").skip(1);
    for (name, t) in r4().iter().filter(|(_, t)| !t.is_abstract) {
        let class = classes.next().unwrap();
        assert!(class.starts_with(&format!("{name}`.\n")), "{name}: {class}");
        let read = names(class, &["self.0.get(\"", "self.0.all(\""]);
        assert_eq!(read, t.names, "{name}");
        assert_eq!(names(class, &["self.with(\""]), t.json_names, "{name}");
        assert_eq!(names(class, &["self, \""]), t.json_names, "{name}");
    }
    assert_eq!(classes.next(), None);
}
