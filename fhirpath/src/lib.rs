//! Finds elements of a FHIR resource with a [FHIRPath](https://hl7.org/fhirpath/N1/), such as `name.given.first()`.
//! `docs/spec.md` lists what it supports.
//!
//! ```
//! use ironfly_fhirpath::{Context, Path};
//!
//! let json = r#"{"resourceType":"Patient","name":[{"use":"official","given":["Peter","James"]},{"given":["Jim"]}]}"#;
//! let patient = ironfly::parse(json).unwrap();
//!
//! let mut context = Context::new();
//! context.constant("name_use", "official");
//! let path = Path::new_with("name.where(use = %name_use).given", &context).unwrap();
//! let given = path.evaluate_with(&patient, &context).unwrap();
//! assert_eq!(given[1].text().unwrap(), "James");
//!
//! let error = Path::new("name.nmae").unwrap_err();
//! assert_eq!(error.to_string(), "5: R4 has no element nmae");
//! ```

mod date;
mod evaluate;
mod number;
mod operators;
mod parser;
mod r4;
mod token;

use ironfly::{Element, Resource};
use parser::{Expression, Used};
use std::{borrow::Cow, collections::HashMap, fmt, ops::RangeInclusive};

/// A path that was read, to evaluate on any number of resources.
#[derive(Debug)]
pub struct Path {
    expression: Expression,
    used: Vec<Used>,
}

impl Path {
    /// Fails if it isn't a FHIRPath, or needs something that isn't supported.
    pub fn new(text: &str) -> Result<Path, Error> {
        Path::new_with(text, &Context::new())
    }

    /// Like [`Path::new`], but the path can use the constants and functions of `context`.
    pub fn new_with(text: &str, context: &Context) -> Result<Path, Error> {
        let (expression, used) = parser::parse(text, context)?;
        Ok(Path { expression, used })
    }

    /// Finds the items, in order. `on` is a `&Resource`, an `&Element`, or what another path found.
    pub fn evaluate<'a>(&self, on: impl Into<Item<'a>>) -> Result<Vec<Item<'a>>, Error> {
        self.evaluate_with(on, &Context::new())
    }

    /// Like [`Path::evaluate`], for a path of [`Path::new_with`]. The constants may have other values by now.
    pub fn evaluate_with<'a>(
        &self,
        on: impl Into<Item<'a>>,
        context: &Context,
    ) -> Result<Vec<Item<'a>>, Error> {
        // First, as the path may not get as far as each.
        for used in &self.used {
            match used {
                Used::Constant(at, name) => context.constant_at(*at, name).map(|_| ())?,
                Used::Function(at, name, count) => {
                    let (allowed, _) = context.function_at(*at, name)?;
                    check_count(allowed, *at, name, *count)?;
                }
            }
        }
        evaluate::evaluate(&self.expression, &on.into(), context)
    }
}

/// One item of a result: found in the resource, or computed.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Item<'a> {
    /// The resource itself, or one inside another, as in `contained`.
    Resource(&'a Resource),
    /// Such as a `given` name, with its extensions.
    Element(&'a Element),
    /// Such as that of `name.exists()`.
    Boolean(bool),
    /// Such as a constant for the number of a row.
    Integer(i32),
    /// Such as `'A'`, or that of `name.given.join(' ')`.
    String(String),
    /// Such as `0.5`, `1 / 3`, or the value of a `decimal`: its exact text, such as `75.50`.
    Decimal(String),
    /// The value of a `date`, as precise as its text: `1974-12` has no day.
    Date(String),
    /// The value of a `dateTime` or an `instant`.
    DateTime(String),
    /// The value of a `time`, such as `18:12:00`.
    Time(String),
}

impl Item<'_> {
    /// The value of a primitive, like [`Element::text`], or a computed one: `true`, `1`, `A`.
    pub fn text(&self) -> Option<Cow<'_, str>> {
        match self {
            Item::Resource(_) => None,
            Item::Element(element) => element.text(),
            Item::Boolean(value) => Some(value.to_string().into()),
            Item::Integer(value) => Some(value.to_string().into()),
            Item::String(value)
            | Item::Decimal(value)
            | Item::Date(value)
            | Item::DateTime(value)
            | Item::Time(value) => Some(value.into()),
        }
    }

    /// A computed boolean, or that of an element such as `active`.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Item::Element(element) => element.as_bool(),
            Item::Boolean(value) => Some(*value),
            _ => None,
        }
    }
}

impl<'a> From<&'a Resource> for Item<'a> {
    fn from(resource: &'a Resource) -> Self {
        Item::Resource(resource)
    }
}

impl<'a> From<&'a Element> for Item<'a> {
    fn from(element: &'a Element) -> Self {
        match element.resource() {
            Some(resource) => Item::Resource(resource),
            None => Item::Element(element),
        }
    }
}

impl From<bool> for Item<'_> {
    fn from(value: bool) -> Self {
        Item::Boolean(value)
    }
}

impl From<i32> for Item<'_> {
    fn from(value: i32) -> Self {
        Item::Integer(value)
    }
}

impl From<&str> for Item<'_> {
    fn from(value: &str) -> Self {
        Item::String(value.into())
    }
}

impl From<String> for Item<'_> {
    fn from(value: String) -> Self {
        Item::String(value)
    }
}

type Function = dyn for<'a> Fn(&[Item<'a>], &[&str]) -> Result<Vec<Item<'a>>, String>;

/// Constants and functions that paths can use.
#[derive(Default)]
pub struct Context {
    constants: HashMap<String, Item<'static>>,
    functions: HashMap<String, (RangeInclusive<usize>, Box<Function>)>,
}

impl Context {
    /// Without any.
    pub fn new() -> Context {
        Context::default()
    }

    /// Adds `%name`, or gives it another value, such as `Item::Date("1978-03-12".into())`.
    /// If its text isn't one of R4, that is an error where a path uses it.
    pub fn constant(&mut self, name: &str, value: impl Into<Item<'static>>) {
        self.constants.insert(name.into(), value.into());
    }

    /// Adds `name()`, also instead of FHIRPath's own. It gets the items before its dot,
    /// and as many `arguments` as this allows: each a type such as `Patient`, or a text such as `'x'`.
    pub fn function(
        &mut self,
        name: &str,
        arguments: RangeInclusive<usize>,
        function: impl for<'a> Fn(&[Item<'a>], &[&str]) -> Result<Vec<Item<'a>>, String> + 'static,
    ) {
        self.functions
            .insert(name.into(), (arguments, Box::new(function)));
    }

    /// The constant that a path uses at `at`.
    fn constant_at(&self, at: usize, name: &str) -> Result<&Item<'static>, Error> {
        let constant = self.constants.get(name);
        let constant = constant.ok_or_else(|| error(at, format!("no constant {name}")))?;
        operators::check(constant, at).map(|()| constant)
    }

    fn function_at(
        &self,
        at: usize,
        name: &str,
    ) -> Result<&(RangeInclusive<usize>, Box<Function>), Error> {
        let function = self.functions.get(name);
        function.ok_or_else(|| error(at, format!("{name} isn't supported")))
    }
}

/// What is wrong with a path. It prints as `5: trace isn't supported`.
#[derive(Debug)]
pub struct Error {
    /// The byte in the path where the problem is, from 0.
    pub at: usize,
    /// The reason, for people.
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}: {}", self.at, self.message)
    }
}

impl std::error::Error for Error {}

fn check_count(
    allowed: &RangeInclusive<usize>,
    at: usize,
    name: &str,
    count: usize,
) -> Result<(), Error> {
    match allowed.contains(&count) {
        true => Ok(()),
        false => Err(wrong_count(at, name, count)),
    }
}

fn wrong_count(at: usize, name: &str, count: usize) -> Error {
    error(at, format!("{name} can't take {count} arguments"))
}

fn error(at: usize, message: impl Into<String>) -> Error {
    let message = message.into();
    Error { at, message }
}
