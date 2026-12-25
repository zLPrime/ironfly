//! Applies the rules to a resource.

use crate::{
    Rules, lines,
    node::Node,
    rules::{Method, Rule},
};
use std::collections::BTreeSet;

/// What was done to a resource. In the order of its labels.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Label {
    Redacted,
}

impl Label {
    /// The labels of Microsoft's tool.
    fn coding(self) -> String {
        let (code, display) = match self {
            Label::Redacted => ("REDACTED", "redacted"),
        };
        format!(r#"{{"system":"{OBSERVATION_VALUE}","code":"{code}","display":"{display}"}}"#)
    }
}

const OBSERVATION_VALUE: &str = "http://terminology.hl7.org/CodeSystem/v3-ObservationValue";

impl Rules {
    /// The resource without what the rules remove, or every error in it.
    pub fn anonymize(&self, json: &str) -> Result<String, Vec<String>> {
        let mut root = Node::new(&ironfly::parse(json).map_err(lines)?);
        self.resource(&mut root).map_err(|why| vec![why])?;
        root.remove_empty();
        // A rule can leave what isn't R4, such as a hash as a boolean.
        let result = ironfly::parse(&root.to_json()).map_err(lines)?;
        Ok(result.to_json())
    }

    fn resource(&self, resource: &mut Node) -> Result<BTreeSet<Label>, String> {
        let mut labels = BTreeSet::new();
        for rule in &self.rules {
            let act = &mut |node: &mut Node| self.decide(node, rule, &mut labels);
            rule.path.visit(resource, act)?;
        }
        self.nested(resource, &mut labels)?;
        if resource.name != "contained" && !labels.is_empty() {
            add_labels(resource, &labels)?;
        }
        Ok(labels)
    }

    /// Finds the resources inside `node`. What was done to them was also done to the one around them.
    fn nested(&self, node: &mut Node, labels: &mut BTreeSet<Label>) -> Result<(), String> {
        for child in &mut node.children {
            match child.is_resource {
                true => labels.extend(self.resource(child)?),
                false => self.nested(child, labels)?,
            }
        }
        Ok(())
    }

    /// Applies the rule to an element and what is inside it, unless an earlier one did.
    fn decide(
        &self,
        node: &mut Node,
        rule: &Rule,
        labels: &mut BTreeSet<Label>,
    ) -> Result<(), String> {
        if node.is_decided {
            return Ok(());
        }
        node.is_decided = true;
        labels.extend(self.apply(node, &rule.method)?);
        for child in node.children.iter_mut().filter(|c| !c.is_resource) {
            self.decide(child, rule, labels)?;
        }
        Ok(())
    }

    fn apply(&self, node: &mut Node, method: &Method) -> Result<Option<Label>, String> {
        Ok(match method {
            Method::Keep => None,
            Method::Redact => node.value.take().map(|_| Label::Redacted),
        })
    }
}

fn add_labels(resource: &mut Node, labels: &BTreeSet<Label>) -> Result<(), String> {
    let codings: Vec<_> = labels.iter().map(|label| label.coding()).collect();
    let new = Node::of_type(
        "Meta",
        &format!(r#"{{"security":[{}]}}"#, codings.join(",")),
    )?;
    let Some(meta) = resource.children.iter_mut().find(|c| c.name == "meta") else {
        let name = "meta".into();
        resource.children.push(Node { name, ..new });
        return Ok(());
    };
    for coding in new.children {
        let json = coding.to_json();
        if !meta
            .children
            .iter()
            .any(|c| c.name == "security" && c.to_json() == json)
        {
            meta.children.push(coding);
        }
    }
    Ok(())
}
