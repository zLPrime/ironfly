//! Applies the rules of R4 in `rules.txt`, which `rules.cs` writes from the official definitions.

use crate::{
    Issue, Severity, resources,
    tree::{Node, Place, visit},
    types,
};
use ironfly::Resource;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::LazyLock,
};

struct Rule {
    key: &'static str,
    severity: Severity,
    /// Such as `SHALL at least contain a contact's details or a reference to an organization`.
    says: &'static str,
}

/// By where they apply, such as `Patient.contact`.
static RULES: LazyLock<BTreeMap<&str, Vec<Rule>>> = LazyLock::new(|| {
    let mut rules: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for line in include_str!("../rules.txt").lines() {
        // `pat-1    error    Patient.contact  SHALL at least contain ..`
        let mut parts = line.splitn(2, ' ');
        let (Some(key), Some(rest)) = (parts.next(), parts.next()) else {
            continue;
        };
        let mut parts = rest.trim_start().splitn(2, ' ');
        let (Some(severity), Some(rest)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Some((context, says)) = rest.trim_start().split_once("  ") else {
            continue;
        };
        let severity = match severity {
            "warning" => Severity::Warning,
            _ => Severity::Error,
        };
        rules.entry(context).or_default().push(Rule {
            key,
            severity,
            says,
        });
    }
    rules
});

/// For each type, such as `StructureDefinition`, the rules that nothing here checks.
static UNCHECKED: LazyLock<HashMap<&str, String>> = LazyLock::new(|| {
    let mut unchecked: HashMap<_, Vec<_>> = HashMap::new();
    let Ok(empty) = Resource::new("Basic") else {
        return HashMap::new();
    };
    visit(&empty, &mut |place| {
        for (context, rules) in RULES.iter() {
            let is_unchecked = |rule: &&Rule| holds(rule.key, context, place).is_none();
            let keys = rules.iter().filter(is_unchecked).map(|rule| rule.key);
            let name = context.split('.').next().unwrap_or_default();
            unchecked.entry(name).or_default().extend(keys);
        }
    });
    let unchecked = unchecked.into_iter().filter(|(_, keys)| !keys.is_empty());
    unchecked
        .map(|(name, keys)| (name, keys.join(", ")))
        .collect()
});

/// `None` if nothing here checks it.
fn holds(key: &str, context: &str, place: &Place) -> Option<bool> {
    types::holds(key, place).or_else(|| resources::holds(key, context, place.node))
}

/// Every rule that doesn't hold, and once for each type, the rules it doesn't check.
pub fn check(resource: &Resource) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut seen = HashSet::new();
    visit(resource, &mut |place| {
        let name = place.node.type_name();
        // Every resource but these three is a DomainResource: https://hl7.org/fhir/R4/resource.html
        let base = match place.node {
            Node::Element(_) => "Element",
            Node::Resource(_) if ["Bundle", "Binary", "Parameters"].contains(&name) => "Resource",
            Node::Resource(_) => "DomainResource",
        };
        let contexts = [base, name, &place.context];
        // For a resource, the last two are the same.
        let count = if name == place.context { 2 } else { 3 };
        for context in contexts.into_iter().take(count) {
            for rule in RULES.get(context).into_iter().flatten() {
                if holds(rule.key, context, place) == Some(false) {
                    let says = rule.says.into();
                    issues.push(Issue::new(
                        rule.severity,
                        "invariant",
                        rule.key,
                        &place.path,
                        says,
                    ));
                }
            }
        }
        if let Some(keys) = UNCHECKED.get(name)
            && seen.insert(name)
        {
            let text = format!("rules of {name} not checked: {keys}");
            issues.push(Issue::information("UNCHECKED_RULES", &place.path, text));
        }
    });
    issues
}
