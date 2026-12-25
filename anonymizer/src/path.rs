//! The part of FHIRPath that rules can use: `Patient.nodesByType('Address').where(city='KeepTest')`.

use crate::node::Node;

pub struct Path {
    /// As written, for errors.
    pub text: String,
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
        let mut rest = Some(text);
        while let Some(text) = rest {
            let (step, after) = step(text)?;
            steps.push(step);
            rest = match after {
                "" => None,
                _ => Some(after.strip_prefix('.')?),
            };
        }
        let resource = match steps.first()? {
            Step::Name(name) if name == "Resource" => None,
            Step::Name(name) if name.starts_with(char::is_uppercase) && name != ANY_DOMAIN => {
                Some(name.clone())
            }
            Step::NodesByType(_) => None,
            _ => return None,
        };
        if let Some(Step::Name(_)) = steps.first() {
            steps.remove(0);
        }
        Some(Path {
            text: text.into(),
            resource,
            steps,
        })
    }

    /// Calls `act` with each element it matches in one resource, from the outside in.
    pub fn visit(&self, resource: &mut Node, act: &mut Act) -> Result<(), String> {
        match &self.resource {
            Some(name) if *name != resource.type_name => Ok(()),
            _ => visit(resource, &self.steps, act).map_err(|why| format!("{}: {why}", self.text)),
        }
    }
}

pub type Act<'a> = dyn FnMut(&mut Node) -> Result<(), String> + 'a;

const ANY_DOMAIN: &str = "DomainResource";

/// The first step, and what follows it.
fn step(text: &str) -> Option<(Step, &str)> {
    if let Some(rest) = text.strip_prefix("nodesByType('") {
        let (name, rest) = rest.split_once("')")?;
        // It would only match nested resources, not the outermost.
        let is_resource =
            ironfly::Resource::new(name).is_ok() || [ANY_DOMAIN, "Resource"].contains(&name);
        return (is_name(name) && !is_resource).then(|| (Step::NodesByType(name.into()), rest));
    }
    let end = |text: &str| text.find(|c: char| !c.is_ascii_alphanumeric());
    let Some(rest) = text.strip_prefix("where(") else {
        let (name, rest) = text.split_at_checked(end(text).unwrap_or(text.len()))?;
        return is_name(name).then(|| (Step::Name(name.into()), rest));
    };
    let (name, rest) = rest.split_at_checked(end(rest)?)?;
    if !is_name(name) {
        return None;
    }
    if let Some(rest) = rest.strip_prefix(".exists())") {
        return Some((Step::Where(name.into(), None), rest));
    }
    let (value, rest) = rest.strip_prefix("='")?.split_once("')")?;
    let is_plain = !value.contains(['\'', '\\']);
    is_plain.then(|| (Step::Where(name.into(), Some(value.into())), rest))
}

fn is_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text.chars().all(|c| c.is_ascii_alphanumeric())
}

fn visit(node: &mut Node, steps: &[Step], act: &mut Act) -> Result<(), String> {
    let Some((step, rest)) = steps.split_first() else {
        return act(node);
    };
    match step {
        Step::Name(name) => {
            for child in node.children.iter_mut().filter(|c| c.is_named(name)) {
                visit(child, rest, act)?;
            }
        }
        Step::NodesByType(type_name) => {
            if node.type_name == *type_name {
                visit(node, rest, act)?;
            }
            for child in node.children.iter_mut().filter(|c| !c.is_resource) {
                visit(child, steps, act)?;
            }
        }
        Step::Where(name, value) => {
            let mut found = node.children.iter().filter(|c| c.is_named(name));
            let holds = match (value, found.next(), found.next()) {
                (None, first, _) => first.is_some(),
                // As in FHIRPath, several never equal one.
                (Some(value), Some(only), None) if only.is_text() => {
                    only.value.as_ref() == Some(value)
                }
                (Some(_), Some(only), None) => {
                    return Err(format!("{name} is a {}, not text", only.type_name));
                }
                (Some(_), ..) => false,
            };
            if holds {
                visit(node, rest, act)?;
            }
        }
    }
    Ok(())
}
