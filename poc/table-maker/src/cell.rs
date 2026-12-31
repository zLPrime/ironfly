//! The values of a table, and how they are written.

use ironfly_fhirpath::Item;

#[derive(Clone)]
pub enum Cell {
    Null,
    Text(String),
    /// A number or a boolean, as in JSON, so a decimal keeps its digits.
    Bare(String),
    List(Vec<Cell>),
}

/// How JSON writes a type.
#[derive(PartialEq)]
pub enum Kind {
    Boolean,
    Integer,
    Decimal,
    Text,
}

impl Kind {
    /// `None` unless it is a primitive type of R4.
    pub fn of(type_name: &str) -> Option<Kind> {
        Some(match type_name {
            "boolean" => Kind::Boolean,
            "integer" | "positiveInt" | "unsignedInt" => Kind::Integer,
            "decimal" => Kind::Decimal,
            "base64Binary" | "canonical" | "code" | "date" | "dateTime" | "id" | "instant"
            | "markdown" | "oid" | "string" | "time" | "uri" | "url" | "uuid" | "xhtml" => {
                Kind::Text
            }
            _ => return None,
        })
    }
}

pub fn type_name<'i>(item: &'i Item) -> &'i str {
    match item {
        Item::Resource(resource) => resource.resource_type(),
        Item::Element(element) => element.type_name(),
        Item::Boolean(_) => "boolean",
        Item::Integer(_) => "integer",
        Item::String(_) => "string",
        Item::Decimal(_) => "decimal",
        Item::Date(_) => "date",
        Item::DateTime(_) => "dateTime",
        Item::Time(_) => "time",
        _ => "unknown",
    }
}

impl Cell {
    /// Fails if it isn't primitive, or doesn't fit the type that the column declares.
    pub fn new(item: &Item, column: &str, declared: Option<&str>) -> Result<Cell, String> {
        let found = type_name(item);
        let Some(kind) = Kind::of(found) else {
            return Err(format!(
                "finds a value of type {found}, which isn't primitive"
            ));
        };
        if let Some(declared) = declared {
            let wanted = Kind::of(declared);
            let fits = wanted.as_ref() == Some(&kind)
                || (wanted, &kind) == (Some(Kind::Decimal), &Kind::Integer);
            if !fits {
                return Err(format!(
                    "finds a value of type {found}, but {column} has the type {declared}"
                ));
            }
        }
        // One with only an extension has no text.
        Ok(match item.text() {
            None => Cell::Null,
            Some(text) if kind == Kind::Text => Cell::Text(text.into()),
            Some(text) => Cell::Bare(text.into()),
        })
    }

    pub fn json(&self) -> String {
        match self {
            Cell::Null => "null".into(),
            Cell::Text(text) => quoted(text),
            Cell::Bare(text) => text.clone(),
            Cell::List(cells) => {
                let cells: Vec<_> = cells.iter().map(Cell::json).collect();
                format!("[{}]", cells.join(","))
            }
        }
    }

    pub fn csv(&self) -> String {
        let text = match self {
            Cell::Null => return String::new(),
            Cell::Text(text) => text,
            _ => &self.json(),
        };
        // An empty text in quotes isn't null.
        match text.is_empty() || text.contains([',', '"', '\n', '\r']) {
            true => format!("\"{}\"", text.replace('"', "\"\"")),
            false => text.clone(),
        }
    }
}

/// As a JSON string.
pub fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}
