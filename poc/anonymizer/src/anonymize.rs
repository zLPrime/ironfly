//! Applies the rules to a resource.

use crate::{
    Rules, date, hash, lines,
    node::Node,
    rules::{Method, Rule},
    substitute::substitute,
};
use std::collections::BTreeSet;

/// What was done to a resource. In the order of its labels.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Label {
    Redacted,
    Abstracted,
    Hashed,
    Perturbed,
    Substituted,
    Generalized,
}

impl Label {
    /// The labels of Microsoft's tool.
    fn coding(self) -> String {
        let (code, display) = match self {
            Label::Redacted => ("REDACTED", "redacted"),
            Label::Abstracted => ("ABSTRED", "abstracted"),
            // Misspelled in the code system: https://hl7.org/fhir/R4/v3/ObservationValue/cs.html
            Label::Hashed => ("CRYTOHASH", "cryptographic hash function"),
            Label::Perturbed => (
                "PERTURBED",
                "exact value is replaced with another exact value",
            ),
            Label::Substituted => (
                "SUBSTITUTED",
                "exact value is replaced with a predefined value",
            ),
            Label::Generalized => (
                "GENERALIZED",
                "exact value is replaced with a general value",
            ),
        };
        // The last three aren't in any code system.
        let system = match self < Label::Perturbed {
            true => r#""system":"http://terminology.hl7.org/CodeSystem/v3-ObservationValue","#,
            false => "",
        };
        format!(r#"{{{system}"code":"{code}","display":"{display}"}}"#)
    }
}

struct Context<'a> {
    /// Of the outermost resource, as the rules so far left it.
    id: &'a str,
    today: i64,
}

impl Rules {
    /// The resource without what the rules remove, or every error in it.
    /// `today` is the number of days since 1970-01-01. It tells who is over 89.
    pub fn anonymize(&self, json: &str, today: i64) -> Result<String, Vec<String>> {
        let mut root = Node::new(&ironfly::parse(json).map_err(lines)?);
        match self.apply_all(&mut root, today) {
            Err(_) if self.skips_errors => {
                root.children.clear();
                let labels = BTreeSet::from([Label::Redacted]);
                add_labels(&mut root, &labels).map_err(|why| vec![why])?;
                Ok(root.to_json())
            }
            result => result,
        }
    }

    fn apply_all(&self, root: &mut Node, today: i64) -> Result<String, Vec<String>> {
        self.resource(root, None, today).map_err(|why| vec![why])?;
        root.remove_empty();
        // A rule can leave what isn't R4, such as a `rank` of 0.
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
        self.nested(resource, &Context { id: &id, today }, &mut labels)?;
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
        let type_name = node.type_name.as_str();
        match (method, node.value.take()) {
            (Method::Substitute(json), _) => {
                let new = Node::of_type(type_name, json);
                let new = new.map_err(|e| format!("replaceWith doesn't fit a {type_name}: {e}"))?;
                substitute(node, &new);
                Ok(Some(Label::Substituted))
            }
            (Method::Generalize { .. }, _)
                if !["integer", "positiveInt", "unsignedInt"].contains(&type_name) =>
            {
                let why = "generalize only works on integers, not on a";
                Err(format!("{why} {type_name}"))
            }
            (_, None) => Ok(None),
            (
                Method::Generalize {
                    cases,
                    keeps_others,
                },
                Some(value),
            ) => {
                let number = value.parse().map_err(|_| "not an integer")?;
                node.value = match cases.iter().find(|c| c.holds(number)) {
                    Some(case) => Some(case.result.to_string()),
                    None => keeps_others.then_some(value),
                };
                Ok(Some(Label::Generalized))
            }
            (Method::Redact, Some(value)) => Ok(Some(self.redact(node, value, context))),
            (Method::DateShift, Some(value))
                if ["date", "dateTime", "instant"].contains(&type_name) =>
            {
                let days = date::shift_days(context.id, &self.parameters.date_shift_key);
                node.value = date::shift(&value, days, context.today);
                match node.value {
                    Some(_) => Ok(Some(Label::Perturbed)),
                    None => Ok(Some(self.redact(node, value, context))),
                }
            }
            (Method::CryptoHash, Some(_)) if !node.is_text() => Err(format!(
                "cryptoHash only works on text, not on a {type_name}"
            )),
            (Method::CryptoHash, Some(value)) => {
                let key = &self.parameters.crypto_hash_key;
                let is_reference = node.parent_type == "Reference" && node.name == "reference";
                node.value = Some(match is_reference {
                    true => hash::reference(&value, key),
                    false => hash::hmac(key.as_bytes(), value.as_bytes()),
                });
                Ok(Some(Label::Hashed))
            }
            (Method::Keep | Method::DateShift, value) => {
                node.value = value;
                Ok(None)
            }
        }
    }

    /// Leaves nothing of a value, or the part of it that the parameters allow.
    fn redact(&self, node: &mut Node, value: String, context: &Context) -> Label {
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
        let is_same = |c: &Node| c.name == "security" && c.to_json() == json;
        if !meta.children.iter().any(is_same) {
            meta.children.push(coding);
        }
    }
    Ok(())
}
