//! The values of a table, and how they are written.

use ironfly_fhirpath::Item;

#[derive(Clone)]
pub enum Cell {
    Null,
    /// With its text, so a decimal keeps its digits.
    Value(Primitive, String),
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

/// The primitive types of R4.
const PRIMITIVES: [(&str, Kind); 20] = [
    ("boolean", Kind::Boolean),
    ("integer", Kind::Integer),
    ("positiveInt", Kind::Integer),
    ("unsignedInt", Kind::Integer),
    ("decimal", Kind::Decimal),
    ("base64Binary", Kind::Text),
    ("canonical", Kind::Text),
    ("code", Kind::Text),
    ("date", Kind::Text),
    ("dateTime", Kind::Text),
    ("id", Kind::Text),
    ("instant", Kind::Text),
    ("markdown", Kind::Text),
    ("oid", Kind::Text),
    ("string", Kind::Text),
    ("time", Kind::Text),
    ("uri", Kind::Text),
    ("url", Kind::Text),
    ("uuid", Kind::Text),
    ("xhtml", Kind::Text),
];

/// One of `PRIMITIVES`. Only a reference, as each cell has one.
pub type Primitive = &'static (&'static str, Kind);

pub fn primitive(type_name: &str) -> Option<Primitive> {
    PRIMITIVES.iter().find(|(name, _)| *name == type_name)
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
    pub fn new(item: &Item, column: &str, declared: Option<Primitive>) -> Result<Cell, String> {
        let found = type_name(item);
        let Some(primitive) = primitive(found) else {
            return Err(format!(
                "finds a value of type {found}, which isn't primitive"
            ));
        };
        if let Some((declared, wanted)) = declared {
            let kind = &primitive.1;
            if wanted != kind && (wanted, kind) != (&Kind::Decimal, &Kind::Integer) {
                return Err(format!(
                    "finds a value of type {found}, but {column} has the type {declared}"
                ));
            }
        }
        // One with only an extension has no text.
        Ok(match item.text() {
            None => Cell::Null,
            Some(text) => Cell::Value(primitive, text.into()),
        })
    }

    /// Of its value, or of each in the list.
    pub fn types(&self) -> Vec<Primitive> {
        match self {
            Cell::Null => Vec::new(),
            Cell::Value(primitive, _) => vec![primitive],
            Cell::List(cells) => cells.iter().flat_map(Cell::types).collect(),
        }
    }

    pub fn json(&self) -> String {
        match self {
            Cell::Null => "null".into(),
            Cell::Value((_, Kind::Text), text) => quoted(text),
            Cell::Value(_, text) => text.clone(),
            Cell::List(cells) => {
                let cells: Vec<_> = cells.iter().map(Cell::json).collect();
                format!("[{}]", cells.join(","))
            }
        }
    }

    pub fn csv(&self) -> String {
        let text = match self {
            Cell::Null => return String::new(),
            Cell::Value(_, text) => text,
            Cell::List(_) => &self.json(),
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
