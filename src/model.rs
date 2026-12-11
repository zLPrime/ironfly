//! Holds any resource as a tree, and writes it as JSON or text.

use crate::meta::Definition;
use std::fmt;

/// A parsed resource. `Display` shows it as a tree.
#[derive(Debug)]
pub struct Resource {
    pub(crate) type_name: &'static str,
    pub(crate) elements: Vec<Element>,
}

/// Items of a repeating element are separate, next to each other.
#[derive(Debug)]
pub(crate) struct Element {
    pub definition: &'static Definition,
    pub type_name: &'static str,
    pub value: Value,
}

#[derive(Debug)]
pub(crate) enum Value {
    /// JSON text, such as `75.50` or `"kg"`.
    Primitive(String),
    Raw(String),
    Complex(Vec<Element>),
}

impl Resource {
    pub fn to_json(&self) -> String {
        let mut fields = vec![format!("\"resourceType\":\"{}\"", self.type_name)];
        fields.extend(json_fields(&self.elements));
        format!("{{{}}}", fields.join(","))
    }
}

fn json_fields(elements: &[Element]) -> Vec<String> {
    let mut fields = Vec::new();
    for items in elements.chunk_by(|a, b| a.definition.name == b.definition.name) {
        let Some(definition) = items.first().map(|i| i.definition) else {
            continue; // Never happens: a chunk has at least one item.
        };
        let values: Vec<_> = items.iter().map(|i| i.value.to_json()).collect();
        let values = values.join(",");
        let name = &definition.json_name;
        fields.push(if definition.repeats {
            format!("\"{name}\":[{values}]")
        } else {
            format!("\"{name}\":{values}")
        });
    }
    fields
}

impl Value {
    fn to_json(&self) -> String {
        match self {
            Value::Primitive(text) | Value::Raw(text) => text.clone(),
            Value::Complex(elements) => format!("{{{}}}", json_fields(elements).join(",")),
        }
    }
}

impl fmt::Display for Resource {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f, "{}", self.type_name)?;
        write_tree(f, &self.elements, "  ")
    }
}

fn write_tree(f: &mut fmt::Formatter, elements: &[Element], indent: &str) -> fmt::Result {
    for element in elements {
        let name = element.definition.name;
        write!(f, "{indent}{name}: {}", element.type_name)?;
        match &element.value {
            Value::Primitive(text) => {
                let unquoted = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
                writeln!(f, " = {}", unquoted.unwrap_or(text))?;
            }
            Value::Raw(text) => writeln!(f, " = {text}")?,
            Value::Complex(children) => {
                writeln!(f)?;
                write_tree(f, children, &format!("{indent}  "))?;
            }
        }
    }
    Ok(())
}
