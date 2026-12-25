//! A resource as a tree that rules can change in any order. Ironfly's own never leaves the shape of R4, not even in between.

use ironfly::{Element, Resource};
use serde_json::Value;

#[derive(Clone)]
pub struct Node {
    /// As defined, such as `value[x]`.
    pub name: String,
    pub type_name: String,
    /// The type of what it is in, such as `Age` for its `value`.
    pub parent_type: String,
    /// A primitive's, without JSON escapes.
    pub value: Option<String>,
    pub children: Vec<Node>,
    pub is_resource: bool,
    pub repeats: bool,
    /// A rule matched it, so later ones skip it.
    pub is_decided: bool,
}

impl Node {
    pub fn new(resource: &Resource) -> Node {
        let type_name = resource.resource_type();
        Node {
            name: String::new(),
            type_name: type_name.into(),
            parent_type: String::new(),
            value: None,
            children: nodes(resource.children(), type_name),
            is_resource: true,
            repeats: false,
            is_decided: false,
        }
    }

    /// The elements of a new `Quantity` or the like, or its value if it is a primitive.
    /// Only for types that `value[x]` can have.
    pub fn of_type(type_name: &str, json: &str) -> Result<Node, String> {
        let name = json_name("value[x]", type_name);
        let json = format!(
            r#"{{"resourceType":"Parameters","parameter":[{{"name":"x","{name}":{json}}}]}}"#
        );
        let parameters = ironfly::parse(&json).map_err(|e| crate::lines(e).join(", "))?;
        let parameter = parameters.get("parameter");
        let value = parameter.and_then(|p| nodes(p.get("value[x]").into_iter(), "").pop());
        value.ok_or("no value".into())
    }

    /// Also everything inside it.
    pub fn decide(&mut self) {
        self.is_decided = true;
        self.children.iter_mut().for_each(Node::decide);
    }

    /// Its own `id`, or empty without one.
    pub fn id(&self) -> String {
        let id = self.children.iter().find(|c| c.name == "id");
        id.and_then(|c| c.value.clone()).unwrap_or_default()
    }

    /// `value`, `value[x]` or `valueQuantity`.
    pub fn is_named(&self, name: &str) -> bool {
        self.name.strip_suffix("[x]").unwrap_or(&self.name) == name
            || json_name(&self.name, &self.type_name) == name
    }

    /// Not a number, a boolean or a date.
    pub fn is_text(&self) -> bool {
        let others = ["date", "dateTime", "instant", "time"];
        self.type_name.starts_with(char::is_lowercase)
            && !BARE.contains(&self.type_name.as_str())
            && !others.contains(&self.type_name.as_str())
    }

    /// Removes the elements left without a value or children, and the extensions R4 doesn't allow without a `url` or content:
    /// <https://hl7.org/fhir/R4/extensibility.html#Extension>
    pub fn remove_empty(&mut self) {
        self.children.iter_mut().for_each(Node::remove_empty);
        self.children.retain(|c| {
            let has = |name| c.children.iter().any(|c| c.is_named(name));
            match c.type_name.as_str() {
                "Extension" => has("url") && (has("value") || has("extension")),
                _ => c.is_resource || c.value.is_some() || !c.children.is_empty(),
            }
        });
    }

    pub fn to_json(&self) -> String {
        let mut fields = Vec::new();
        if self.is_resource {
            fields.push(format!(r#""resourceType":"{}""#, self.type_name));
        }
        let mut done: Vec<&str> = Vec::new();
        for first in &self.children {
            if done.contains(&first.name.as_str()) {
                continue;
            }
            done.push(&first.name);
            let items = self.children.iter().filter(|c| c.name == first.name);
            let name = json_name(&first.name, &first.type_name);
            if !first.is_primitive() {
                fields.extend(first.field(&name, items.map(|i| Some(i.to_json()))));
                continue;
            }
            fields.extend(first.field(&name, items.clone().map(Node::value_json)));
            let metadata = items.map(|i| (!i.children.is_empty()).then(|| i.to_json()));
            fields.extend(first.field(&format!("_{name}"), metadata));
        }
        format!("{{{}}}", fields.join(","))
    }

    /// `None` if no item has a value. If some have, `null` fills the gaps.
    fn field(&self, name: &str, items: impl Iterator<Item = Option<String>>) -> Option<String> {
        let items: Vec<_> = items.collect();
        if items.iter().all(Option::is_none) {
            return None;
        }
        let items: Vec<_> = items
            .into_iter()
            .map(|i| i.unwrap_or("null".into()))
            .collect();
        let items = items.join(",");
        Some(match self.repeats {
            true => format!(r#""{name}":[{items}]"#),
            false => format!(r#""{name}":{items}"#),
        })
    }

    fn is_primitive(&self) -> bool {
        self.type_name.starts_with(char::is_lowercase)
    }

    fn value_json(&self) -> Option<String> {
        let value = self.value.clone()?;
        Some(match BARE.contains(&self.type_name.as_str()) {
            true => value,
            false => Value::from(value).to_string(),
        })
    }
}

/// Without quotes in JSON.
const BARE: [&str; 5] = [
    "boolean",
    "decimal",
    "integer",
    "positiveInt",
    "unsignedInt",
];

fn nodes<'a>(elements: impl Iterator<Item = &'a Element>, parent_type: &str) -> Vec<Node> {
    let node = |e: &Element| {
        let mut node = match e.resource() {
            Some(resource) => Node::new(resource),
            None => Node {
                name: String::new(),
                type_name: e.type_name().into(),
                parent_type: String::new(),
                value: e.text().map(Into::into),
                children: nodes(e.children(), e.type_name()),
                is_resource: false,
                repeats: false,
                is_decided: false,
            },
        };
        node.name = e.name().into();
        node.parent_type = parent_type.into();
        node.repeats = e.repeats();
        node
    };
    elements.map(node).collect()
}

/// `value[x]` as a `dateTime` is `valueDateTime`.
fn json_name(name: &str, type_name: &str) -> String {
    let mut letters = type_name.chars();
    match (name.strip_suffix("[x]"), letters.next()) {
        (Some(prefix), Some(first)) => {
            format!("{prefix}{}{}", first.to_ascii_uppercase(), letters.as_str())
        }
        _ => name.into(),
    }
}
