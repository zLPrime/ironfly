//! Reads a view. Whatever it doesn't know is an error, as ignoring it could change the rows.

use crate::{cell::Kind, keys, rows::lines};
use ironfly::{Category, Resource};
use ironfly_fhirpath::{Context, Item, Path};
use serde_json::{from_str, value::RawValue};
use std::collections::BTreeMap;

/// What to make rows of, such as `{"resource":"Patient","select":[{"column":[{"name":"id","path":"id"}]}]}`.
pub struct View {
    pub(crate) resource: String,
    pub(crate) constants: Vec<(String, Item<'static>)>,
    pub(crate) conditions: Vec<Find>,
    /// Holds those of the view.
    pub(crate) select: Select,
}

pub(crate) struct Select {
    pub each: Each,
    pub columns: Vec<Column>,
    pub selects: Vec<Select>,
    pub union: Vec<Select>,
}

/// What a select makes rows of.
pub(crate) enum Each {
    /// The item around it.
    Same,
    Item(Find),
    ItemOrNull(Find),
    Repeat(Vec<Find>),
}

pub(crate) struct Column {
    pub name: String,
    pub find: Find,
    /// Such as `string`.
    pub type_name: Option<String>,
    pub is_list: bool,
}

/// A path with its text, for errors.
pub(crate) struct Find {
    pub text: String,
    pub path: Path,
}

/// The elements of a view that only describe it.
const DESCRIPTION: [&str; 35] = [
    "approvalDate",
    "author",
    "contact",
    "contained",
    "copyright",
    "copyrightLabel",
    "date",
    "description",
    "editor",
    "effectivePeriod",
    "endorser",
    "experimental",
    "extension",
    "id",
    "identifier",
    "jurisdiction",
    "language",
    "lastReviewDate",
    "meta",
    "profile",
    "publisher",
    "purpose",
    "relatedArtifact",
    "resourceDefinition",
    "reviewer",
    "status",
    "text",
    "title",
    "topic",
    "url",
    "useContext",
    "version",
    "versionAlgorithmCoding",
    "versionAlgorithmString",
    "fhirVersion",
];

impl View {
    /// Reads it from JSON, or tells the first mistake.
    ///
    /// ```
    /// let view = r#"{"resource":"Patient","select":[{"column":[{"name":"n","path":"nmae"}]}]}"#;
    /// let error = ironfly_table_maker::View::new(view).err().unwrap();
    /// assert_eq!(error, "select[0].column[0].path: 0: R4 has no element nmae");
    /// ```
    pub fn new(json: &str) -> Result<View, String> {
        // `serde_json` would drop one of two equal keys. Ironfly reports it, before it asks for a resource of R4.
        let is_other = |c| matches!(c, Category::MissingResourceType | Category::UnknownResource);
        if let Err(errors) = ironfly::parse(json)
            && !errors.iter().any(|e| is_other(e.category))
        {
            return Err(lines(errors));
        }
        let json = from_str(json).map_err(|e| e.to_string())?;
        let known = [
            "resourceType",
            "name",
            "resource",
            "constant",
            "where",
            "select",
        ];
        let view = Fields::new("", json, &[&known[..], &DESCRIPTION].concat())?;
        if let Some(name) = view.text("resourceType")?
            // Version 2 of SQL on FHIR has a URL here.
            && name.rsplit('/').next() != Some("ViewDefinition")
        {
            return Err(view.error("resourceType", "not a ViewDefinition"));
        }
        let versions = view.list("fhirVersion")?;
        let is_r4 = |(_, version): &(_, &RawValue)| version.get().starts_with("\"4.0");
        if !versions.is_empty() && !versions.iter().any(is_r4) {
            return Err(view.error("fhirVersion", "not for R4"));
        }
        if view.fields.contains_key("name") {
            view.name(&mut Vec::new())?;
        }
        let resource = view.needed("resource")?;
        if Resource::new(&resource).is_err() {
            return Err(view.error("resource", format!("R4 has no {resource}")));
        }
        let constants = constants(&view)?;
        let context = context(&constants, None);
        let mut conditions = Vec::new();
        for (at, json) in view.list("where")? {
            let condition = Fields::new(&at, json, &["path", "description"])?;
            conditions.push(condition.path("path", &context)?);
        }
        let mut select = Select {
            each: Each::Same,
            columns: Vec::new(),
            selects: Vec::new(),
            union: Vec::new(),
        };
        let mut names = Vec::new();
        for (at, json) in view.list("select")? {
            select
                .selects
                .push(Select::new(&at, json, &context, &mut names)?);
        }
        if select.selects.is_empty() {
            return Err(view.error("select", "is missing"));
        }
        Ok(View {
            resource,
            constants,
            conditions,
            select,
        })
    }
}

/// What the paths of a view can use. References are followed inside `resource`, if it is a Bundle.
pub(crate) fn context(
    constants: &[(String, Item<'static>)],
    resource: Option<&Resource>,
) -> Context {
    let mut context = Context::new();
    context.constant("rowIndex", 0);
    for (name, value) in constants {
        context.constant(name, value.clone());
    }
    keys::add(&mut context, resource);
    context
}

fn constants(view: &Fields) -> Result<Vec<(String, Item<'static>)>, String> {
    let mut names = vec!["rowIndex".into()];
    let mut constants = Vec::new();
    for (at, json) in view.list("constant")? {
        let known = [
            "name",
            "valueBase64Binary",
            "valueBoolean",
            "valueCanonical",
            "valueCode",
            "valueDate",
            "valueDateTime",
            "valueDecimal",
            "valueId",
            "valueInstant",
            "valueInteger",
            "valueOid",
            "valuePositiveInt",
            "valueString",
            "valueTime",
            "valueUnsignedInt",
            "valueUri",
            "valueUrl",
            "valueUuid",
        ];
        let constant = Fields::new(&at, json, &known)?;
        let name = constant.name(&mut names)?;
        let keys = constant
            .fields
            .keys()
            .filter(|key| key.starts_with("value"));
        let keys: Vec<_> = keys.collect();
        let [key] = keys[..] else {
            return Err(format!("{at}: needs one value, not {}", keys.len()));
        };
        let json = constant.fields.get(key).map_or("", |json| json.get());
        let value = match key.as_str() {
            "valueBoolean" => Item::Boolean(constant.is_true(key)?),
            "valueInteger" | "valuePositiveInt" | "valueUnsignedInt" => {
                let number = from_str(json);
                let error = |_| constant.error(key, format!("{json} isn't an integer"));
                Item::Integer(number.map_err(error)?)
            }
            "valueDecimal" if json.starts_with(|c: char| c == '-' || c.is_ascii_digit()) => {
                Item::Decimal(json.into())
            }
            "valueDecimal" => return Err(constant.error(key, "not a number")),
            "valueDate" => Item::Date(constant.needed(key)?),
            "valueDateTime" | "valueInstant" => Item::DateTime(constant.needed(key)?),
            "valueTime" => Item::Time(constant.needed(key)?),
            _ => Item::String(constant.needed(key)?),
        };
        constants.push((name, value));
    }
    Ok(constants)
}

impl Select {
    /// `names` has those of all columns before it.
    fn new(
        at: &str,
        json: &RawValue,
        context: &Context,
        names: &mut Vec<String>,
    ) -> Result<Select, String> {
        let ways = ["forEach", "forEachOrNull", "repeat"];
        let known = [&ways[..], &["column", "select", "unionAll"]].concat();
        let fields = Fields::new(at, json, &known)?;
        let ways: Vec<_> = ways
            .iter()
            .filter(|w| fields.fields.contains_key(**w))
            .collect();
        let each = match ways[..] {
            [] => Each::Same,
            [&"forEach"] => Each::Item(fields.path("forEach", context)?),
            [&"forEachOrNull"] => Each::ItemOrNull(fields.path("forEachOrNull", context)?),
            [_] => {
                let mut paths = Vec::new();
                for (at, json) in fields.list("repeat")? {
                    let text = from_str(json.get()).map_err(|_| format!("{at}: not a text"))?;
                    paths.push(Find::new(&at, text, context)?);
                }
                Each::Repeat(paths)
            }
            [a, b, ..] => return Err(format!("{at}: has both {a} and {b}")),
        };
        let mut select = Select {
            each,
            columns: Vec::new(),
            selects: Vec::new(),
            union: Vec::new(),
        };
        for (at, json) in fields.list("column")? {
            select.columns.push(Column::new(&at, json, context, names)?);
        }
        for (at, json) in fields.list("select")? {
            select.selects.push(Select::new(&at, json, context, names)?);
        }
        let before = names.clone();
        for (at, json) in fields.list("unionAll")? {
            // Each part has the same names, so those of the others don't count.
            *names = before.clone();
            let part = Select::new(&at, json, context, names)?;
            if let Some(first) = select.union.first()
                && !has_same_columns(first, &part)
            {
                let why = "needs the same columns as the first part, with the same types";
                return Err(format!("{at}: {why}"));
            }
            select.union.push(part);
        }
        Ok(select)
    }

    /// Its own, then those of the selects inside, then those of its `unionAll`.
    pub fn columns(&self) -> Vec<&Column> {
        let inside = self.selects.iter().chain(self.union.first());
        let inside = inside.flat_map(Select::columns);
        self.columns.iter().chain(inside).collect()
    }
}

fn has_same_columns(a: &Select, b: &Select) -> bool {
    let (a, b) = (a.columns(), b.columns());
    let is_same = |(a, b): (&&Column, &&Column)| {
        let types = a.type_name.as_ref().zip(b.type_name.as_ref());
        a.name == b.name && a.is_list == b.is_list && types.is_none_or(|(a, b)| a == b)
    };
    a.len() == b.len() && a.iter().zip(&b).all(is_same)
}

impl Column {
    fn new(
        at: &str,
        json: &RawValue,
        context: &Context,
        names: &mut Vec<String>,
    ) -> Result<Column, String> {
        let known = ["name", "path", "type", "collection", "description", "tag"];
        let column = Fields::new(at, json, &known)?;
        let mut type_name = column.text("type")?;
        if let Some(name) = &mut type_name {
            if let Some(short) = name.strip_prefix("http://hl7.org/fhir/StructureDefinition/") {
                *name = short.into();
            }
            if Kind::of(name).is_none() {
                let why = format!("{name} isn't a primitive type of R4");
                return Err(column.error("type", why));
            }
        }
        Ok(Column {
            name: column.name(names)?,
            find: column.path("path", context)?,
            type_name,
            is_list: column.fields.contains_key("collection") && column.is_true("collection")?,
        })
    }
}

impl Find {
    fn new(at: &str, text: String, context: &Context) -> Result<Find, String> {
        let path = Path::new_with(&text, context).map_err(|e| format!("{at}: {e}"))?;
        Ok(Find { text, path })
    }
}

/// An object in the view.
struct Fields<'a> {
    /// Where it is, such as `select[0].column[1]`.
    at: String,
    /// The text of each value, as a `Value` would lose digits of a decimal.
    fields: BTreeMap<String, &'a RawValue>,
}

impl<'a> Fields<'a> {
    fn new(at: &str, json: &'a RawValue, known: &[&str]) -> Result<Fields<'a>, String> {
        let fields = from_str(json.get()).map_err(|_| format!("{at}: not an object"))?;
        let fields = Fields {
            at: at.into(),
            fields,
        };
        for key in fields.fields.keys() {
            // `_title` has only an id or extensions.
            let name = key.strip_prefix('_').unwrap_or(key);
            if !known.contains(&name) && !["id", "extension"].contains(&name) {
                return Err(fields.error(key, "isn't supported"));
            }
        }
        Ok(fields)
    }

    fn place(&self, name: &str) -> String {
        match self.at.as_str() {
            "" => name.into(),
            at => format!("{at}.{name}"),
        }
    }

    fn error(&self, name: &str, why: impl std::fmt::Display) -> String {
        format!("{}: {why}", self.place(name))
    }

    fn text(&self, name: &str) -> Result<Option<String>, String> {
        let text = self.fields.get(name).map(|json| from_str(json.get()));
        text.transpose().map_err(|_| self.error(name, "not a text"))
    }

    fn needed(&self, name: &str) -> Result<String, String> {
        let text = self.text(name)?;
        text.ok_or_else(|| self.error(name, "is missing"))
    }

    fn is_true(&self, name: &str) -> Result<bool, String> {
        let json = self.fields.get(name).map_or("", |json| json.get());
        from_str(json).map_err(|_| self.error(name, "not true or false"))
    }

    fn path(&self, name: &str, context: &Context) -> Result<Find, String> {
        Find::new(&self.place(name), self.needed(name)?, context)
    }

    /// The `name`, which none of `names` may be, and adds it to them.
    fn name(&self, names: &mut Vec<String>) -> Result<String, String> {
        let name = self.needed("name")?;
        let is_allowed = |c: char| c.is_ascii_alphanumeric() || c == '_';
        if !name.starts_with(|c: char| c.is_ascii_alphabetic()) || !name.chars().all(is_allowed) {
            let why = "isn't a name: only letters, digits and _, first a letter";
            return Err(self.error("name", format!("{name} {why}")));
        }
        if names.contains(&name) {
            return Err(self.error("name", format!("{name} is there twice")));
        }
        names.push(name.clone());
        Ok(name)
    }

    /// Each item with its place. None if there is no such list.
    fn list(&self, name: &str) -> Result<Vec<(String, &'a RawValue)>, String> {
        let Some(json) = self.fields.get(name) else {
            return Ok(Vec::new());
        };
        let items: Result<Vec<&RawValue>, _> = from_str(json.get());
        let items = items.map_err(|_| self.error(name, "not a list"))?;
        if items.is_empty() {
            return Err(self.error(name, "is empty"));
        }
        let place = |(i, item)| (format!("{}[{i}]", self.place(name)), item);
        Ok(items.into_iter().enumerate().map(place).collect())
    }
}
