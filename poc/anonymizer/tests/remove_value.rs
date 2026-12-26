//! What `redact` would need to remove a value but keep its metadata: see `docs/api-requests.md`.
//! It is right, but too long and slow for the anonymizer, which refuses such rules.

#![allow(clippy::unwrap_used)]

use ironfly::{Element, Error, Input, Object, Resource};
use std::collections::HashSet;
use walk::{json_name, walk};

#[path = "../src/walk.rs"]
mod walk;

/// Removes a primitive's value, but keeps its `id` and extensions.
/// `remove` would take those too, and `set` keeps the value. So this replaces what is around it by a copy without the value.
pub fn remove_value(resource: &mut Resource, path: &str) -> Result<bool, Vec<Error>> {
    let outer = path.rsplit_once('.').map(|(outer, _)| outer);
    let elements = walk(resource);
    let has_metadata = |(p, e): &(String, &Element)| p == path && e.children().next().is_some();
    if !elements.iter().any(has_metadata) {
        return resource.remove(path); // An earlier call removed it.
    }
    let mut copy = Copy {
        lists: elements
            .iter()
            .filter_map(|(path, _)| path.strip_suffix("[0]"))
            .collect(),
        removed: path,
        metadata: Vec::new(),
    };
    let around = elements
        .iter()
        .find(|(path, _)| Some(path.as_str()) == outer);
    let (object, metadata) = match around {
        Some((outer, element)) => (
            copy.object(element.children(), &format!("{outer}.")),
            copy.metadata,
        ),
        None => (copy.object(resource.children(), ""), copy.metadata),
    };
    match outer {
        Some(outer) => resource.set(outer, object)?,
        None => *resource = Resource::from_object(resource.resource_type(), object)?,
    }
    // From the last, as those inside others come first.
    for (path, object) in metadata.into_iter().rev() {
        resource.set(&path, object)?;
    }
    Ok(true)
}

struct Copy<'a> {
    /// The paths of repeating elements, such as `name` and `name[0].given`.
    lists: HashSet<&'a str>,
    /// The path of the value to leave out.
    removed: &'a str,
    /// Of primitives that also have a value. An `Object` can't have both, so it is set later.
    metadata: Vec<(String, Object)>,
}

impl Copy<'_> {
    /// `start` is the path before these elements, such as `name[1].`.
    fn object<'a>(&mut self, elements: impl Iterator<Item = &'a Element>, start: &str) -> Object {
        let elements: Vec<_> = elements.collect();
        let mut object = Object::new();
        for items in elements.chunk_by(|a, b| a.name() == b.name()) {
            let Some(first) = items.first() else { continue };
            let name = format!("{start}{}", first.name());
            let repeats = self.lists.contains(name.as_str());
            let mut new: Vec<Input> = Vec::new();
            for (i, element) in items.iter().enumerate() {
                let path = if repeats {
                    format!("{name}[{i}]")
                } else {
                    name.clone()
                };
                if let Some(resource) = element.resource() {
                    new.push(resource.clone().into());
                    continue;
                }
                let inner = self.object(element.children(), &format!("{path}."));
                match element.text().filter(|_| path != self.removed) {
                    Some(text) => {
                        if element.children().next().is_some() {
                            self.metadata.push((path, inner));
                        }
                        new.push(text.into_owned().into());
                    }
                    None => new.push(inner.into()),
                }
            }
            let new = if repeats { new.into() } else { new.remove(0) };
            object = object.with(&json_name(first), new);
        }
        object
    }
}

#[test]
fn the_metadata_stays() {
    let extension = r#"{"extension":[{"url":"http://example.org/x","valueString":"A","_valueString":{"id":"a"}}]}"#;
    let json = r#"{"resourceType":"Patient","name":[{"given":["B","C"],"_given":[META,META]},{"family":"D","_family":META}],"birthDate":"2000-01-01","_birthDate":META}"#;
    let mut patient = ironfly::parse(&json.replace("META", extension)).unwrap();
    for path in ["name[0].given[0]", "name[1].family", "birthDate"] {
        assert!(remove_value(&mut patient, path).unwrap());
    }
    let expected = r#"{"resourceType":"Patient","name":[{"given":[null,"C"],"_given":[META,META]},{"_family":META}],"_birthDate":META}"#;
    assert_eq!(patient.to_json(), expected.replace("META", extension));
}
