//! The part of FHIRPath that rules can use: `Patient.nodesByType('Address').where(city='KeepTest')`.

use ironfly::{Element, Resource};
use std::{collections::HashSet, iter};

pub struct Path {
    /// As written, for errors.
    text: String,
    /// `None` for every resource.
    resource: Option<String>,
    steps: Vec<Step>,
}

enum Step {
    Name(String),
    NodesByType(String),
    /// `where(city='KeepTest')`, or without a text, `where(city.exists())`.
    Where(String, Option<String>),
}

impl Path {
    /// `None` if it isn't supported.
    pub fn new(text: &str) -> Option<Path> {
        let mut steps = Vec::new();
        let mut rest = text;
        loop {
            let (step, after) = step(rest)?;
            steps.push(step);
            if after.is_empty() {
                break;
            }
            rest = after.strip_prefix('.')?;
        }
        let resource = match steps.first()? {
            Step::Name(name) if name == "DomainResource" => return None,
            Step::Name(name) if name.starts_with(char::is_uppercase) => Some(name.clone()),
            Step::NodesByType(_) => None,
            _ => return None,
        };
        if resource.is_some() {
            steps.remove(0);
        }
        let resource = resource.filter(|name| name != "Resource");
        let text = text.into();
        Some(Path {
            text,
            resource,
            steps,
        })
    }

    /// Whether it is about this type of resource.
    pub fn is_for(&self, resource_type: &str) -> bool {
        self.resource
            .as_ref()
            .is_none_or(|name| name == resource_type)
    }

    /// The paths it matches in a resource with these `elements`, such as `name[0].given[1]`. The resource itself is "".
    /// A redacted element still exists, but has no text.
    pub fn find(
        &self,
        elements: &[(String, &Element)],
        redacted: &HashSet<String>,
    ) -> Result<HashSet<String>, String> {
        let mut found = HashSet::from([String::new()]);
        for step in &self.steps {
            found = match step {
                Step::Name(name) => paths(elements, |path, element| {
                    is_named(element, name)
                        && around(path).nth(1).is_some_and(|p| found.contains(p))
                }),
                Step::NodesByType(name) => paths(elements, |path, element| {
                    element.type_name() == name && is_in(&found, path)
                }),
                Step::Where(name, text) => {
                    found.retain(|outer| {
                        let is_child = |path: &str| around(path).nth(1) == Some(outer);
                        let mut named = elements
                            .iter()
                            .filter(|(p, e)| is_child(p) && is_named(e, name));
                        match (text, named.next(), named.next()) {
                            (None, first, _) => first.is_some(),
                            // As in FHIRPath, several never equal one.
                            (Some(text), Some((path, e)), None) => {
                                !redacted.contains(path) && e.text().is_some_and(|t| t == *text)
                            }
                            _ => false,
                        }
                    });
                    found
                }
            };
            if elements
                .iter()
                .any(|(path, e)| e.resource().is_some() && found.contains(path))
            {
                let why = "leads to a nested resource, which needs rules of its own, such as Patient.name";
                return Err(format!("{} {why}", self.text));
            }
        }
        Ok(found)
    }
}

fn paths(
    elements: &[(String, &Element)],
    matches: impl Fn(&str, &Element) -> bool,
) -> HashSet<String> {
    let matching = elements.iter().filter(|(path, e)| matches(path, e));
    matching.map(|(path, _)| path.clone()).collect()
}

/// `name[0].given[1]`, then `name[0]`, then "", which is the resource.
pub fn around(path: &str) -> impl Iterator<Item = &str> {
    iter::successors(Some(path), |path| match path.rsplit_once('.') {
        Some((outer, _)) => Some(outer),
        None => (!path.is_empty()).then_some(""),
    })
}

/// Whether an element, or one around it, is among these.
pub fn is_in(paths: &HashSet<String>, path: &str) -> bool {
    around(path).any(|p| paths.contains(p))
}

/// `value` or `valueQuantity` for `value[x]`.
fn is_named(element: &Element, name: &str) -> bool {
    let is_type = |rest: &str| rest.is_empty() || rest.eq_ignore_ascii_case(element.type_name());
    match element.name().strip_suffix("[x]") {
        Some(choice) => name.strip_prefix(choice).is_some_and(is_type),
        None => element.name() == name,
    }
}

/// The first step, and what follows it.
fn step(text: &str) -> Option<(Step, &str)> {
    if let Some(rest) = text.strip_prefix("nodesByType('") {
        let (name, rest) = word(rest)?;
        // It would only match nested resources, not the outermost.
        let is_resource =
            Resource::new(name).is_ok() || ["DomainResource", "Resource"].contains(&name);
        let rest = rest.strip_prefix("')").filter(|_| !is_resource)?;
        return Some((Step::NodesByType(name.into()), rest));
    }
    if let Some(rest) = text.strip_prefix("where(") {
        let (name, rest) = word(rest)?;
        if let Some(rest) = rest.strip_prefix(".exists())") {
            return Some((Step::Where(name.into(), None), rest));
        }
        let (value, rest) = rest.strip_prefix("='")?.split_once("')")?;
        let is_plain = !value.contains(['\'', '\\']);
        return is_plain.then(|| (Step::Where(name.into(), Some(value.into())), rest));
    }
    word(text).map(|(name, rest)| (Step::Name(name.into()), rest))
}

/// The letters and digits at the start, and what follows them.
fn word(text: &str) -> Option<(&str, &str)> {
    let end = text.find(|c: char| !c.is_ascii_alphanumeric());
    let (word, rest) = text.split_at_checked(end.unwrap_or(text.len()))?;
    word.starts_with(char::is_alphabetic)
        .then_some((word, rest))
}
