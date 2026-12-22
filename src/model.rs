//! Holds any resource as a tree, and writes it as JSON or text.

use crate::meta::Definition;
use std::fmt;

/// A parsed or new resource. `Display` shows it as a tree.
#[derive(Clone, Debug)]
pub struct Resource {
    pub(crate) type_name: &'static str,
    pub(crate) elements: Vec<Element>,
}

/// One item of an element, such as one `given` name. Items of a repeating element are next to each other.
#[derive(Clone, Debug)]
pub struct Element {
    pub(crate) definition: &'static Definition,
    pub(crate) type_name: &'static str,
    /// `None` if the JSON only has metadata, such as `_birthDate`.
    pub(crate) value: Option<Value>,
    pub(crate) metadata: Option<Value>,
}

#[derive(Clone, Debug)]
pub(crate) enum Value {
    /// JSON text, such as `75.50` or `"kg"`.
    Primitive(String),
    Complex(Vec<Element>),
    /// Inside another, such as in `contained`.
    Resource(Resource),
    /// Fills a gap in an array.
    Null,
}

impl Resource {
    /// How many levels of objects and arrays its JSON has.
    pub(crate) fn depth(&self) -> usize {
        depth(&self.elements)
    }

    /// Writes it as compact JSON.
    ///
    /// ```
    /// let json = r#"{"resourceType":"Patient","multipleBirthInteger":2}"#;
    /// assert_eq!(ironfly::parse(json).unwrap().to_json(), json);
    /// ```
    ///
    /// Every value keeps its exact text. A key may move: `resourceType` comes first, and `_birthDate` after `birthDate`.
    pub fn to_json(&self) -> String {
        let mut fields = vec![format!("\"resourceType\":\"{}\"", self.type_name)];
        fields.extend(json_fields(&self.elements));
        format!("{{{}}}", fields.join(","))
    }
}

fn depth(elements: &[Element]) -> usize {
    let depths = elements.iter().map(|e| {
        let values = [&e.value, &e.metadata].into_iter().flatten();
        let depths = values.map(|value| match value {
            Value::Complex(elements) => depth(elements),
            Value::Resource(resource) => resource.depth(),
            Value::Primitive(_) | Value::Null => 0,
        });
        usize::from(e.definition.repeats) + depths.max().unwrap_or_default()
    });
    1 + depths.max().unwrap_or_default()
}

fn json_fields(elements: &[Element]) -> Vec<String> {
    let mut fields = Vec::new();
    for items in elements.chunk_by(|a, b| a.definition.name == b.definition.name) {
        let Some(definition) = items.first().map(|i| i.definition) else {
            continue; // Never happens: a chunk has at least one item.
        };
        let values = items.iter().map(|i| i.value.as_ref());
        let metadata = items.iter().map(|i| i.metadata.as_ref());
        fields.extend(json_field(definition, &definition.json_name, values));
        if let Some(name) = &definition.metadata_name {
            fields.extend(json_field(definition, name, metadata));
        }
    }
    fields
}

/// `None` if no item has a value. If some have, `null` fills the gaps.
fn json_field<'a>(
    definition: &Definition,
    name: &str,
    values: impl Iterator<Item = Option<&'a Value>> + Clone,
) -> Option<String> {
    if values.clone().all(|v| v.is_none()) {
        return None;
    }
    let values: Vec<_> = values
        .map(|v| v.map_or_else(|| "null".into(), Value::to_json))
        .collect();
    let mut text = values.join(",");
    if definition.repeats {
        text = format!("[{text}]");
    }
    Some(format!("\"{name}\":{text}"))
}

impl Value {
    fn to_json(&self) -> String {
        match self {
            Value::Primitive(text) => text.clone(),
            Value::Null => "null".into(),
            Value::Complex(elements) => format!("{{{}}}", json_fields(elements).join(",")),
            Value::Resource(resource) => resource.to_json(),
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
            Some(Value::Primitive(text)) => {
                let unquoted = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
                writeln!(f, " = {}", unquoted.unwrap_or(text))?;
            }
            Some(Value::Complex(_) | Value::Resource(_) | Value::Null) | None => writeln!(f)?,
        }
        for value in [&element.value, &element.metadata] {
            let children = match value {
                Some(Value::Complex(children)) => children,
                Some(Value::Resource(resource)) => &resource.elements,
                _ => continue,
            };
            write_tree(f, children, &format!("{indent}  "))?;
        }
    }
    Ok(())
}
