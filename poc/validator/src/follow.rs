//! Follows references to contained resources and to other entries of a Bundle.

use crate::{
    Issue, Severity,
    tree::{Node, visit},
};
use ironfly::{Category, Element, Error, Resource};
use std::{borrow::Cow, collections::HashMap};

/// An issue for each reference to something of a type that isn't allowed there, or isn't the one it states.
pub fn follow(resource: &Resource) -> Vec<Issue> {
    let mut entries: HashMap<Cow<str>, &Resource> = HashMap::new();
    let mut references = Vec::new();
    visit(resource, &mut |place| match place.node {
        Node::Element(e) if e.type_name() == "Reference" => {
            if let Some(to) = e.get("reference").and_then(Element::text) {
                references.push((place.clone(), e, to));
            }
        }
        Node::Element(e) => {
            let url = e.get("fullUrl").and_then(Element::text);
            let inside = e.get("resource").and_then(Element::resource);
            if let Some((url, inside)) = url.zip(inside).filter(|_| place.context == "Bundle.entry")
            {
                entries.insert(url, inside);
            }
        }
        Node::Resource(_) => {}
    });

    // Many references are alike, such as each `Observation.subject` to a Patient.
    let mut known: HashMap<(String, &str), Option<String>> = HashMap::new();
    let mut issues = Vec::new();
    for (place, reference, to) in references {
        let found = match to.strip_prefix('#') {
            Some("") => Some(place.root),
            Some(id) => contained(place.root, id),
            None => entries.get(&to).copied(),
        };
        let Some(actual) = found.map(Resource::resource_type) else {
            continue;
        };
        let why = match reference.get("type").and_then(Element::text) {
            Some(stated) if stated == actual => None,
            Some(stated) => Some(format!("the reference is to a {actual}, not a {stated}")),
            None => {
                let kind = (
                    format!(
                        "{} {}",
                        place.resource.resource_type(),
                        without_indexes(&place.inner)
                    ),
                    actual,
                );
                let ask = || why_not(place.resource, &place.inner, actual);
                known.entry(kind).or_insert_with(ask).clone()
            }
        };
        if let Some(why) = why {
            let id = "INVALID_REFERENCE";
            issues.push(Issue::new(Severity::Error, "value", id, &place.path, why));
        }
    }
    issues
}

/// Why the reference at this path can't lead to such a resource. Ironfly's API doesn't tell which can, but
/// `validate` checks a reference that has the `type`, so give one to a copy: see `docs/api-requests.md`.
fn why_not(resource: &Resource, path: &str, actual: &str) -> Option<String> {
    let mut copy = resource.clone();
    copy.set(&format!("{path}.type"), actual).ok()?;
    let errors = copy.validate().err()?;
    let path = format!("{}.{path}", resource.resource_type());
    let is_same = |e: &Error| e.category == Category::InvalidReference && e.path == path;
    errors.into_iter().find(is_same).map(|error| error.message)
}

/// `performer[].actor` for `performer[3].actor`.
fn without_indexes(path: &str) -> String {
    path.chars().filter(|c| !c.is_ascii_digit()).collect()
}

fn contained<'a>(root: &'a Resource, id: &str) -> Option<&'a Resource> {
    let mut contained = root.all("contained").filter_map(Element::resource);
    contained.find(|r| {
        r.get("id")
            .and_then(Element::text)
            .is_some_and(|text| text == id)
    })
}
