//! `and`, `or`, `=` and `!=`, on items that were found.

use crate::{
    Error, Item, error,
    evaluate::{single, type_name, value},
    parser::Operator,
    r4,
};

/// `None` is an empty result.
pub fn operate(
    left: &[Item],
    operator: Operator,
    right: &[Item],
    at: usize,
) -> Result<Option<bool>, Error> {
    // For `and`, false decides whatever the other side is. For `or`, true does.
    let decides = match operator {
        Operator::Equal => return equal(left, right, at),
        Operator::NotEqual => return Ok(equal(left, right, at)?.map(|is_equal| !is_equal)),
        Operator::And => false,
        Operator::Or => true,
    };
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
    let (left, right) = (values(left, at)?, values(right, at)?);
    if left.is_empty() || right.is_empty() {
        return Ok(None);
    }
    let mut is_equal = left.len() == right.len();
    for (a, b) in left.iter().zip(&right) {
        is_equal &= match (a, b) {
            (Item::Boolean(a), Item::Boolean(b)) => a == b,
            (Item::String(a), Item::String(b)) => a == b,
            (Item::Resource(_) | Item::Element(_), Item::Resource(_) | Item::Element(_))
            | (Item::Integer(_), Item::Integer(_)) => {
                let message = format!("can't compare {} yet", type_name(a));
                return Err(error(at, message));
            }
            _ => false,
        };
    }
    Ok(Some(is_equal))
}

/// Without the primitives that have only metadata.
pub fn values<'a>(items: &[Item<'a>], at: usize) -> Result<Vec<Item<'a>>, Error> {
    let values = items.iter().map(|item| value(item, at));
    values.filter_map(Result::transpose).collect()
}
