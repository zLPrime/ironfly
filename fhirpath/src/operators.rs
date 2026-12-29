//! The operators, such as `and` and `=`, on items that were found.

use crate::{
    Error, Item,
    date::Date,
    error,
    evaluate::{one, single, type_name, value},
    number::{Number, calculate, negate},
    parser::Operator,
    r4,
};
use std::cmp::Ordering;

/// `None` is an empty result.
pub fn operate<'a>(
    left: &[Item<'a>],
    operator: Operator,
    right: &[Item<'a>],
    at: usize,
) -> Result<Option<Item<'a>>, Error> {
    let ordered = |fits: fn(Ordering) -> bool| {
        Ok(match (one(left, at)?, one(right, at)?) {
            (Some(a), Some(b)) => order(&a, &b, at)?.map(fits),
            _ => None,
        })
    };
    let result = match operator {
        Operator::Equal => equal(left, right, at),
        Operator::NotEqual => Ok(equal(left, right, at)?.map(|is_equal| !is_equal)),
        Operator::Less => ordered(Ordering::is_lt),
        Operator::LessOrEqual => ordered(Ordering::is_le),
        Operator::Greater => ordered(Ordering::is_gt),
        Operator::GreaterOrEqual => ordered(Ordering::is_ge),
        Operator::Add | Operator::Subtract | Operator::Multiply | Operator::Divide => {
            return Ok(match (one(left, at)?, one(right, at)?) {
                (Some(a), Some(b)) => math(&a, operator, &b, at)?,
                _ => None,
            });
        }
        // For `and`, false decides whatever the other side is. For `or`, true does.
        Operator::And => either(false, left, right, at),
        Operator::Or => either(true, left, right, at),
    };
    Ok(result?.map(Item::Boolean))
}

/// `decides`, if one side is that.
fn either(decides: bool, left: &[Item], right: &[Item], at: usize) -> Result<Option<bool>, Error> {
    Ok(match (boolean(left, at)?, boolean(right, at)?) {
        (Some(a), Some(b)) if a != decides && b != decides => Some(!decides),
        (a, b) if a == Some(decides) || b == Some(decides) => Some(decides),
        _ => None,
    })
}

/// One item that isn't a boolean counts as true:
/// <https://hl7.org/fhirpath/N1/#singleton-evaluation-of-collections>.
pub fn boolean(items: &[Item], at: usize) -> Result<Option<bool>, Error> {
    let Some(item) = single(items, at)? else {
        return Ok(None);
    };
    let name = type_name(item);
    let has_value = !r4::is_primitive(name) || item.text().is_some();
    Ok(match name {
        "boolean" => item.as_bool(),
        _ => has_value.then_some(true),
    })
}

fn equal(left: &[Item], right: &[Item], at: usize) -> Result<Option<bool>, Error> {
    let (left, right) = (values(left), values(right));
    if left.is_empty() || right.is_empty() {
        return Ok(None);
    }
    let mut result = Some(left.len() == right.len());
    for (a, b) in left.iter().zip(&right) {
        let is_equal = match (a, b) {
            (Item::Boolean(a), Item::Boolean(b)) => Some(a == b),
            _ if comparable(a, b) => order(a, b, at)?.map(Ordering::is_eq),
            _ => Some(false),
        };
        // One pair that differs decides. Otherwise, one that nobody knows does.
        if result == Some(true) || is_equal == Some(false) {
            result = is_equal;
        }
    }
    Ok(result)
}

/// Whether `=` has to look at the values, or can't: a Quantity also compares with a number.
fn comparable(a: &Item, b: &Item) -> bool {
    let kind = |item: &Item| match item {
        Item::Boolean(_) => "boolean",
        Item::Integer(_) | Item::Decimal(_) => "number",
        Item::Element(e) if r4::is_a(e.type_name(), "Quantity") => "number",
        Item::String(_) => "text",
        Item::Date(_) | Item::DateTime(_) => "date",
        Item::Time(_) => "time",
        Item::Resource(_) | Item::Element(_) => "",
    };
    let is_found = |item: &Item| matches!(item, Item::Resource(_) | Item::Element(_));
    kind(a) == kind(b) || is_found(a) && is_found(b)
}

/// `None` if it depends on what one of them doesn't tell.
fn order(a: &Item, b: &Item, at: usize) -> Result<Option<Ordering>, Error> {
    Ok(match (a, b) {
        (Item::String(a), Item::String(b)) => Some(a.cmp(b)),
        (Item::Integer(_) | Item::Decimal(_), Item::Integer(_) | Item::Decimal(_)) => {
            Some(number(a, at)?.compare(&number(b, at)?))
        }
        (Item::Time(_), Item::Time(_))
        | (Item::Date(_) | Item::DateTime(_), Item::Date(_) | Item::DateTime(_)) => {
            date(a, at)?.compare(&date(b, at)?)
        }
        _ => {
            let message = format!("can't compare {} with {}", type_name(a), type_name(b));
            return Err(error(at, message));
        }
    })
}

/// `None` if the result is too large: <https://hl7.org/fhirpath/N1/#math-2>.
fn math<'a>(a: &Item, operator: Operator, b: &Item, at: usize) -> Result<Option<Item<'a>>, Error> {
    Ok(match (a, operator, b) {
        (Item::String(a), Operator::Add, Item::String(b)) => Some(Item::String(format!("{a}{b}"))),
        (Item::Integer(a), Operator::Add, Item::Integer(b)) => a.checked_add(*b).map(Item::Integer),
        (Item::Integer(a), Operator::Subtract, Item::Integer(b)) => {
            a.checked_sub(*b).map(Item::Integer)
        }
        (Item::Integer(a), Operator::Multiply, Item::Integer(b)) => {
            a.checked_mul(*b).map(Item::Integer)
        }
        (Item::Integer(_) | Item::Decimal(_), _, Item::Integer(_) | Item::Decimal(_)) => {
            calculate(&number(a, at)?, operator, &number(b, at)?).map(Item::Decimal)
        }
        _ => {
            let message = format!("can't calculate {} and {}", type_name(a), type_name(b));
            return Err(error(at, message));
        }
    })
}

/// `None` if the integer would be too large.
pub fn sign<'a>(is_negative: bool, item: Item<'a>, at: usize) -> Result<Option<Item<'a>>, Error> {
    check(&item, at)?;
    Ok(match item {
        Item::Integer(_) | Item::Decimal(_) if !is_negative => Some(item),
        Item::Integer(integer) => integer.checked_neg().map(Item::Integer),
        Item::Decimal(text) => Some(Item::Decimal(negate(&text))),
        _ => return Err(error(at, format!("no sign for {}", type_name(&item)))),
    })
}

/// The lowest or highest that a value can mean, as only its digits are known. `None` if it can't have this precision.
pub fn boundary<'a>(
    item: &Item,
    is_high: bool,
    precision: Option<i32>,
    at: usize,
) -> Result<Option<Item<'a>>, Error> {
    Ok(match item {
        Item::Integer(_) | Item::Decimal(_) => number(item, at)?
            .boundary(is_high, precision.unwrap_or(8))
            .map(Item::Decimal),
        Item::Date(_) | Item::DateTime(_) | Item::Time(_) => {
            date(item, at)?.boundary(item, is_high, precision)
        }
        _ => return Err(error(at, format!("no boundary for {}", type_name(item)))),
    })
}

/// Whether R4 allows the text of an item that a program made.
pub fn check(item: &Item, at: usize) -> Result<(), Error> {
    match item {
        Item::Decimal(_) => number(item, at).map(|_| ()),
        Item::Date(_) | Item::DateTime(_) | Item::Time(_) => date(item, at).map(|_| ()),
        _ => Ok(()),
    }
}

fn date<'i>(item: &'i Item, at: usize) -> Result<Date<'i>, Error> {
    Date::read(item).ok_or_else(|| {
        let text = item.text().unwrap_or_default();
        error(at, format!("{text} isn't a {} of R4", type_name(item)))
    })
}

fn number(item: &Item, at: usize) -> Result<Number, Error> {
    let text = item.text().unwrap_or_default();
    Number::read(&text).ok_or_else(|| error(at, format!("{text} isn't a decimal, or too large")))
}

/// Without the primitives that have only metadata.
pub fn values<'a>(items: &[Item<'a>]) -> Vec<Item<'a>> {
    items.iter().filter_map(value).collect()
}
