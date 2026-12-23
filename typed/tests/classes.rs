//! Compares the classes that `build.rs` wrote with `meta/r4.txt`.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

const CLASSES: &str = include_str!(concat!(env!("OUT_DIR"), "/classes.rs"));

/// The elements of each type, such as `birthDate` and `deceased[x]`, and whether it is abstract.
fn r4() -> BTreeMap<&'static str, (Vec<&'static str>, bool)> {
    let mut types = BTreeMap::new();
    let lines = include_str!("../../meta/r4.txt").lines();
    let mut current = "";
    for line in lines.filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let name = line.split_whitespace().next().unwrap();
        if line.starts_with(' ') {
            let (elements, _): &mut (Vec<_>, bool) = types.get_mut(current).unwrap();
            elements.push(name.trim_start_matches('@'));
        } else {
            current = name;
            let base = line.split_whitespace().nth(1).and_then(|b| types.get(b));
            let elements = base.map(|(elements, _)| elements.clone());
            let is_abstract = line.ends_with(" abstract");
            types.insert(name, (elements.unwrap_or_default(), is_abstract));
        }
    }
    types
}

/// The order is that of the names, so the file is the same each time.
#[test]
fn each_type_has_a_class_that_reads_every_element() {
    let mut classes = CLASSES.split("/// R4's `").skip(1);
    for (name, (elements, _)) in r4().iter().filter(|(_, (_, is_abstract))| !is_abstract) {
        let class = classes.next().unwrap();
        assert!(class.starts_with(&format!("{name}`.\n")), "{name}: {class}");
        let read: Vec<_> = class
            .split("self.0.")
            .filter_map(|code| code.strip_prefix("get(\"").or(code.strip_prefix("all(\"")))
            .filter_map(|code| Some(code.split_once('"')?.0))
            .collect();
        assert_eq!(&read, elements, "{name}");
    }
    assert_eq!(classes.next(), None);
}
