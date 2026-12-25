//! Applies the rules to a resource.

use crate::{
    Rules, date, lines,
    node::Node,
    rules::{Method, Rule},
};
use std::collections::BTreeSet;

/// What was done to a resource. In the order of its labels.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Label {
    Redacted,
    Abstracted,
    Perturbed,
}

impl Label {
    /// The labels of Microsoft's tool.
    fn coding(self) -> String {
        let (code, display) = match self {
            Label::Redacted => ("REDACTED", "redacted"),
            Label::Abstracted => ("ABSTRED", "abstracted"),
            // These have no code system.
            Label::Perturbed => {
                let display = "exact value is replaced with another exact value";
                return format!(r#"{{"code":"PERTURBED","display":"{display}"}}"#);
            }
        };
        format!(r#"{{"system":"{OBSERVATION_VALUE}","code":"{code}","display":"{display}"}}"#)
    }
}

const OBSERVATION_VALUE: &str = "http://terminology.hl7.org/CodeSystem/v3-ObservationValue";

impl Rules {
    /// The resource without what the rules remove, or every error in it.
    /// `today` is the number of days since 1970-01-01. It tells who is over 89.
    pub fn anonymize(&self, json: &str, today: i64) -> Result<String, Vec<String>> {
        let mut root = Node::new(&ironfly::parse(json).map_err(lines)?);
        self.resource(&mut root, None, today)
            .map_err(|why| vec![why])?;
        root.remove_empty();
        // A rule can leave what isn't R4, such as a hash as a boolean.
        let result = ironfly::parse(&root.to_json()).map_err(lines)?;
        Ok(result.to_json())
    }

    /// `outer_id` is the `id` of the outermost resource, unless this is it.
    fn resource(
        &self,
        resource: &mut Node,
        outer_id: Option<&str>,
        today: i64,
    ) -> Result<BTreeSet<Label>, String> {
        let mut labels = BTreeSet::new();
        for rule in &self.rules {
            // An earlier rule can have changed it.
            let id = outer_id.map_or_else(|| resource.id(), Into::into);
            let context = Context { id: &id, today };
            let act = &mut |node: &mut Node| self.decide(node, rule, &context, &mut labels);
            rule.path.visit(resource, act)?;
        }
        let id = outer_id.map_or_else(|| resource.id(), Into::into);
        let context = Context { id: &id, today };
        self.nested(resource, &context, &mut labels)?;
        if resource.name != "contained" && !labels.is_empty() {
            add_labels(resource, &labels)?;
        }
        Ok(labels)
    }

    /// Finds the resources inside `node`. What was done to them was also done to the one around them.
    fn nested(
        &self,
        node: &mut Node,
        context: &Context,
        labels: &mut BTreeSet<Label>,
    ) -> Result<(), String> {
        for child in &mut node.children {
            match child.is_resource {
                true => labels.extend(self.resource(child, Some(context.id), context.today)?),
                false => self.nested(child, context, labels)?,
            }
        }
        Ok(())
    }

    /// Applies the rule to an element and what is inside it, unless an earlier one did.
    fn decide(
        &self,
        node: &mut Node,
        rule: &Rule,
        context: &Context,
        labels: &mut BTreeSet<Label>,
    ) -> Result<(), String> {
        if node.is_decided {
            return Ok(());
        }
        node.is_decided = true;
        labels.extend(self.apply(node, &rule.method, context)?);
        for child in node.children.iter_mut().filter(|c| !c.is_resource) {
            self.decide(child, rule, context, labels)?;
        }
        Ok(())
    }

    fn apply(
        &self,
        node: &mut Node,
        method: &Method,
        context: &Context,
    ) -> Result<Option<Label>, String> {
        let Some(value) = node.value.as_deref() else {
            return Ok(None);
        };
        Ok(match method {
            Method::Keep => None,
            Method::Redact => Some(self.redact(node, context)),
            Method::DateShift
                if !["date", "dateTime", "instant"].contains(&node.type_name.as_str()) =>
            {
                None
            }
            Method::DateShift => {
                let days = date::shift_days(context.id, &self.parameters.date_shift_key);
                match date::shift(value, days, context.today) {
                    Some(shifted) => {
                        node.value = Some(shifted);
                        Some(Label::Perturbed)
                    }
                    None => Some(self.redact(node, context)),
                }
            }
        })
    }

    /// Removes a value, or leaves the part of it that the parameters allow.
    fn redact(&self, node: &mut Node, context: &Context) -> Label {
        let value = node.value.take().unwrap_or_default();
        let parameters = &self.parameters;
        match node.type_name.as_str() {
            // Not an instant, which needs a time: https://hl7.org/fhir/R4/datatypes.html#instant
            "date" | "dateTime" if parameters.leaves_years => {
                node.value = date::year(&value, context.today);
            }
            "decimal" if parameters.leaves_ages && node.parent_type == "Age" => {
                node.value = Some(value).filter(|v| v.parse().is_ok_and(|age: f64| age <= 89.0));
            }
            _ if parameters.leaves_zip_codes && node.name == "postalCode" => {
                let restricted = &parameters.restricted_zip_codes;
                let start = match restricted.iter().any(|r| value.starts_with(r)) {
                    true => 0,
                    false => 3,
                };
                let hide = |(i, c): (usize, char)| match i >= start && c.is_numeric() {
                    true => '0',
                    false => c,
                };
                node.value = Some(value.chars().enumerate().map(hide).collect());
                return Label::Abstracted;
            }
            _ => {}
        }
        Label::Redacted
    }
}

struct Context<'a> {
    /// Of the outermost resource, as the rules so far left it.
    id: &'a str,
    today: i64,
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
