//! Finds the items of a path that was read.

use crate::{
    Context, Error, Item, error,
    operators::{boolean, boundary, operate, sign, values},
    parser::{Expression, Part, Start, Step},
    r4,
};
use ironfly::Element;

type Items<'a> = Result<Vec<Item<'a>>, Error>;

/// `this` is the item the path starts from, or in `where`, the one it tests.
pub fn evaluate<'a>(expression: &Expression, this: &Item<'a>, context: &Context) -> Items<'a> {
    let (at, start) = &expression.start;
    let mut items = match start {
        Start::Operators(parts) => {
            let mut found = Vec::new();
            for (at, part) in parts {
                let items = match part {
                    Part::Operand(operand) => evaluate(operand, this, context)?,
                    part => combine(part, *at, &mut found)?,
                };
                found.push(items);
            }
            found.pop().unwrap_or_default()
        }
        _ => first_items(start, *at, this, context)?,
    };
    for (at, step) in &expression.steps {
        items = apply(step, *at, items, this, context)?;
    }
    Ok(items)
}

/// Takes what a sign or an operator works on from the end of `found`.
fn combine<'a>(part: &Part, at: usize, found: &mut Vec<Vec<Item<'a>>>) -> Items<'a> {
    let last = found.pop().unwrap_or_default();
    let result = match part {
        Part::Operand(_) => return Ok(last),
        Part::Sign(is_negative) => {
            let number = one(&last, at)?;
            let signed = number.map(|number| sign(*is_negative, number, at));
            signed.transpose()?.flatten()
        }
        Part::Operator(operator) => {
            let left = found.pop().unwrap_or_default();
            operate(&left, *operator, &last, at)?
        }
    };
    Ok(result.into_iter().collect())
}

/// Apart from `evaluate`, which so needs less of the stack for brackets inside each other.
fn first_items<'a>(start: &Start, at: usize, this: &Item<'a>, context: &Context) -> Items<'a> {
    Ok(vec![match start {
        Start::Type(name) if !r4::is_a(type_name(this), name) => {
            let message = format!("needs type {name}, not {}", type_name(this));
            return Err(error(at, message));
        }
        Start::Value(value) => value.clone(),
        Start::Constant(name) => context.constant_at(at, name)?.clone(),
        _ => this.clone(),
    }])
}

fn apply<'a>(
    step: &Step,
    at: usize,
    mut items: Vec<Item<'a>>,
    this: &Item<'a>,
    context: &Context,
) -> Items<'a> {
    // An argument starts from `this` too, except the criteria of `where` and `exists`.
    let argument = |expression| evaluate(expression, this, context);
    match step {
        Step::Name(name) => {
            let mut found = Vec::new();
            for item in items {
                children(&item, name, at, &mut found)?;
            }
            return Ok(found);
        }
        Step::Index(index) => {
            return match one(&argument(index)?, at)? {
                Some(Item::Integer(index)) => {
                    let index = usize::try_from(index).ok();
                    let item = index.and_then(|i| items.into_iter().nth(i));
                    Ok(item.into_iter().collect())
                }
                Some(_) => Err(error(at, "not a number of an item")),
                None => Ok(Vec::new()),
            };
        }
        Step::Where(criteria) => return filter(criteria, at, items, context),
        Step::Exists(criteria) => {
            if let Some(criteria) = criteria {
                items = filter(criteria, at, items, context)?;
            }
            return Ok(vec![Item::Boolean(!items.is_empty())]);
        }
        Step::Empty => return Ok(vec![Item::Boolean(items.is_empty())]),
        Step::OfType(name) => items.retain(|item| match item {
            Item::Resource(_) | Item::Element(_) => r4::is_a(type_name(item), name),
            Item::String(_) => name == "String",
            // `Date` is the type of a computed value, `date` R4's.
            _ => name.starts_with(char::is_uppercase) && name.eq_ignore_ascii_case(type_name(item)),
        }),
        Step::Extension(url) => {
            let url = argument(url)?;
            let Some(url) = text(&url, at)? else {
                return Ok(Vec::new());
            };
            let mut found = Vec::new();
            for item in items {
                match item {
                    Item::Resource(r) => found.extend(r.extensions(&url).map(Item::from)),
                    Item::Element(e) => found.extend(e.extensions(&url).map(Item::from)),
                    _ => {}
                }
            }
            return Ok(found);
        }
        Step::Not => {
            let result = boolean(&items, at)?;
            return Ok(result.map(|b| Item::Boolean(!b)).into_iter().collect());
        }
        Step::Join(separator) => {
            let separator = match separator {
                Some(separator) => text(&argument(separator)?, at)?,
                None => Some(String::new()),
            };
            return join(&items, separator, at);
        }
        Step::Boundary(is_high, precision) => {
            let precision = precision.as_ref().map(argument).transpose()?;
            return find_boundary(&items, *is_high, precision, at);
        }
        Step::Function(name, arguments) => {
            let (_, function) = context.function_at(at, name)?;
            let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
            return function(&items, &arguments).map_err(|message| error(at, message));
        }
    }
    Ok(items)
}

// Both apart from `apply`, which so needs less of the stack.

fn join<'a>(items: &[Item<'a>], separator: Option<String>, at: usize) -> Items<'a> {
    let mut texts = Vec::new();
    for item in values(items) {
        match item {
            Item::String(text) => texts.push(text),
            other => {
                let message = format!("needs text, not {}", type_name(&other));
                return Err(error(at, message));
            }
        }
    }
    let separator = separator.filter(|_| !texts.is_empty());
    let joined = separator.map(|separator| Item::String(texts.join(&separator)));
    Ok(joined.into_iter().collect())
}

fn find_boundary<'a>(
    items: &[Item<'a>],
    is_high: bool,
    precision: Option<Vec<Item>>,
    at: usize,
) -> Items<'a> {
    let precision = precision.map(|precision| one(&precision, at)).transpose()?;
    let digits = match &precision {
        Some(Some(Item::Integer(digits))) => Some(*digits),
        Some(Some(other)) => {
            let message = format!("{} isn't a precision", type_name(other));
            return Err(error(at, message));
        }
        Some(None) | None => None,
    };
    let Some(item) = one(items, at)? else {
        return Ok(Vec::new());
    };
    let found = boundary(&item, is_high, digits, at)?;
    // A precision that is empty gives nothing, but doesn't hide an error.
    let found = found.filter(|_| !matches!(precision, Some(None)));
    Ok(found.into_iter().collect())
}

/// Adds the elements of this name in `item`.
fn children<'a>(
    item: &Item<'a>,
    name: &str,
    at: usize,
    found: &mut Vec<Item<'a>>,
) -> Result<(), Error> {
    let mut add = |child: &'a Element| {
        let choice = child.name().strip_suffix("[x]");
        if choice.unwrap_or(child.name()) == name {
            found.push(child.into());
            return Ok(());
        }
        // `valueQuantity`, as in JSON. R4's names don't tell, as Device.property has an element of this name.
        let type_name = choice.and_then(|choice| name.strip_prefix(choice));
        match type_name.is_some_and(|name| name.eq_ignore_ascii_case(child.type_name())) {
            true => {
                let choice = choice.unwrap_or_default();
                let message = format!("needs {choice}.ofType({})", child.type_name());
                Err(error(at, message))
            }
            false => Ok(()),
        }
    };
    match item {
        Item::Resource(resource) => resource.children().try_for_each(add),
        // R4 gives each primitive a `value`: https://hl7.org/fhir/R4/fhirpath.html#functions
        Item::Element(e) if name == "value" && r4::is_primitive(e.type_name()) => {
            found.extend(value(item));
            Ok(())
        }
        Item::Element(element) => element.children().try_for_each(&mut add),
        _ => Ok(()),
    }
}

/// The items for which `criteria` is true. If it is empty, the item is left out.
fn filter<'a>(
    criteria: &Expression,
    at: usize,
    items: Vec<Item<'a>>,
    context: &Context,
) -> Items<'a> {
    let mut kept = Vec::new();
    for item in items {
        let keep = match evaluate(criteria, &item, context)?.as_slice() {
            [] => false,
            [result] if type_name(result) == "boolean" => result.as_bool() == Some(true),
            _ => return Err(error(at, "not a boolean")),
        };
        if keep {
            kept.push(item);
        }
    }
    Ok(kept)
}

pub fn single<'i, 'a>(items: &'i [Item<'a>], at: usize) -> Result<Option<&'i Item<'a>>, Error> {
    match items {
        [] => Ok(None),
        [item] => Ok(Some(item)),
        _ => Err(error(at, format!("needs one item, not {}", items.len()))),
    }
}

/// The value of the only item.
pub fn one<'a>(items: &[Item<'a>], at: usize) -> Result<Option<Item<'a>>, Error> {
    Ok(single(items, at)?.and_then(value))
}

fn text(items: &[Item], at: usize) -> Result<Option<String>, Error> {
    match one(items, at)? {
        Some(Item::String(text)) => Ok(Some(text)),
        Some(_) => Err(error(at, "not a text")),
        None => Ok(None),
    }
}

/// A primitive element as a computed value, or `None` if it has only metadata. Other items stay as they are.
pub fn value<'a>(item: &Item<'a>) -> Option<Item<'a>> {
    let Item::Element(element) = item else {
        return Some(item.clone());
    };
    let name = element.type_name();
    if !r4::is_primitive(name) {
        return Some(item.clone());
    }
    let kind = match name {
        "boolean" => return element.as_bool().map(Item::Boolean),
        "integer" | "positiveInt" | "unsignedInt" => return element.as_i32().map(Item::Integer),
        "decimal" => Item::Decimal,
        "date" => Item::Date,
        "dateTime" | "instant" => Item::DateTime,
        "time" => Item::Time,
        _ => Item::String,
    };
    element.text().map(|text| kind(text.into()))
}

pub fn type_name<'i>(item: &'i Item) -> &'i str {
    match item {
        Item::Resource(resource) => resource.resource_type(),
        Item::Element(element) => element.type_name(),
        Item::Boolean(_) => "boolean",
        Item::Integer(_) => "integer",
        Item::String(_) => "text",
        Item::Decimal(_) => "decimal",
        Item::Date(_) => "date",
        Item::DateTime(_) => "dateTime",
        Item::Time(_) => "time",
    }
}
