//! Reads a view. Whatever it doesn't know is an error, as ignoring it could change the rows.

use crate::{
    cell::{Primitive, primitive},
    keys,
    rows::lines,
};
use ironfly::{Category, Element, Resource};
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
    /// Of each column, once it has a value.
    pub(crate) types: Vec<Option<Primitive>>,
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
    pub declared: Option<Primitive>,
    pub is_list: bool,
}

/// A path with its text, for errors.
pub(crate) struct Find {
    pub text: String,
    pub path: Path,
}

/// The `resourceType` in version 2 of SQL on FHIR.
const VERSION_2: &str = "https://sql-on-fhir.org/ig/StructureDefinition/ViewDefinition";

/// The elements of a view that only describe it.
const DESCRIPTION: [&str; 34] = [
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
            "fhirVersion",
            "name",
            "resource",
            "constant",
            "where",
            "select",
        ];
        let view = Fields::new("", json, &known, &DESCRIPTION)?;
        let is_view = |name: &str| ["ViewDefinition", VERSION_2].contains(&name);
        if !view.text("resourceType")?.is_none_or(|name| is_view(&name)) {
            return Err(view.error("resourceType", "not a ViewDefinition"));
        }
        let versions = view.list("fhirVersion")?;
        let is_r4 = |(_, version): &(_, &RawValue)| {
            version.get() == "\"4.0\"" || version.get().starts_with("\"4.0.")
        };
        if !versions.is_empty() && !versions.iter().any(is_r4) {
            return Err(view.error("fhirVersion", "not for R4"));
        }
        if let Some(name) = view.text("name")? {
            add_name("name", Some(name), &mut Vec::new())?;
        }
        let resource = view.needed("resource")?;
        if Resource::new(&resource).is_err() {
            return Err(view.error("resource", format!("R4 has no {resource}")));
        }
        let constants = constants(&view)?;
        let context = context(&constants, None);
        let mut conditions = Vec::new();
        for (at, json) in view.list("where")? {
            let condition = Fields::new(&at, json, &["path"], &["description"])?;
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
        if names.is_empty() {
            return Err(view.error("select", "has no column"));
        }
        Ok(View {
            resource,
            constants,
            conditions,
            types: vec![None; select.columns().len()],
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
        // A parameter has the same elements, so Ironfly checks the value.
        let text = format!(r#"{{"resourceType":"Parameters","parameter":[{json}]}}"#);
        let parsed = ironfly::parse(&text);
        let parsed = parsed.map_err(|e| lines(e).replace("Parameters.parameter[0]", &at))?;
        let constant = parsed.get("parameter").ok_or("no constant")?;
        for name in ["part", "resource", "modifierExtension"] {
            if constant.get(name).is_some() {
                return Err(format!("{at}.{name}: isn't supported"));
            }
        }
        let text = |name| constant.get(name).and_then(Element::text).map(String::from);
        let name = add_name(&format!("{at}.name"), text("name"), &mut names)?;
        let value = constant.get("value[x]").zip(text("value[x]"));
        let (element, text) = value.ok_or_else(|| format!("{at}: has no primitive value"))?;
        let value = match (element.type_name(), element.as_i32()) {
            ("boolean", _) => Item::Boolean(text == "true"),
            ("date", _) => Item::Date(text),
            ("dateTime" | "instant", _) => Item::DateTime(text),
            ("time", _) => Item::Time(text),
            (_, Some(number)) => Item::Integer(number),
            ("decimal", _) => Item::Decimal(text),
            _ => Item::String(text),
        };
        constants.push((name, value));
    }
    Ok(constants)
}

/// Checks a name, which none of `names` may be, and adds it to them. `at` is where it is.
fn add_name(at: &str, name: Option<String>, names: &mut Vec<String>) -> Result<String, String> {
    let name = name.ok_or_else(|| format!("{at}: is missing"))?;
    let is_allowed = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) || !name.chars().all(is_allowed) {
        let why = "isn't a name: only letters, digits and _, first a letter";
        return Err(format!("{at}: {name} {why}"));
    }
    if names.contains(&name) {
        return Err(format!("{at}: {name} is there twice"));
    }
    names.push(name.clone());
    Ok(name)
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
        let fields = Fields::new(at, json, &known, &[])?;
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
    let kinds = |select: &Select| -> Vec<_> {
        let columns = select.columns().into_iter();
        let kind = |c: &Column| (c.name.clone(), c.declared, c.is_list);
        columns.map(kind).collect()
    };
    kinds(a) == kinds(b)
}

impl Column {
    fn new(
        at: &str,
        json: &RawValue,
        context: &Context,
        names: &mut Vec<String>,
    ) -> Result<Column, String> {
        let known = ["name", "path", "type", "collection"];
        let column = Fields::new(at, json, &known, &["description", "tag"])?;
        let mut declared = None;
        if let Some(name) = column.text("type")? {
            let short = name.strip_prefix("http://hl7.org/fhir/StructureDefinition/");
            let name = short.unwrap_or(&name);
            let why = || column.error("type", format!("{name} isn't a primitive type of R4"));
            declared = Some(primitive(name).ok_or_else(why)?);
        }
        Ok(Column {
            name: add_name(&column.place("name"), column.text("name")?, names)?,
            find: column.path("path", context)?,
            declared,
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
    /// `skipped` are elements that don't change the rows.
    fn new(
        at: &str,
        json: &'a RawValue,
        known: &[&str],
        skipped: &[&str],
    ) -> Result<Fields<'a>, String> {
        let fields = from_str(json.get()).map_err(|_| format!("{at}: not an object"))?;
        let fields = Fields {
            at: at.into(),
            fields,
        };
        for key in fields.fields.keys() {
            // `_title` has the id or extensions of `title`.
            let name = key.strip_prefix('_').unwrap_or(key);
            let is_skipped = skipped.contains(&name) || ["id", "extension"].contains(&name);
            if !known.contains(&&**key) && !is_skipped {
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
