//! The primitive types.

use crate::json::Kind;

/// Whether the JSON has the right type, or `None` if `type_name` isn't a primitive type.
pub fn fits(type_name: &str, kind: &Kind) -> Option<bool> {
    Some(match type_name {
        "boolean" => matches!(kind, Kind::Boolean),
        "decimal" | "integer" | "positiveInt" | "unsignedInt" => matches!(kind, Kind::Number),
        "base64Binary" | "canonical" | "code" | "date" | "dateTime" | "id" | "instant"
        | "markdown" | "string" | "time" | "uri" | "url" => matches!(kind, Kind::String(_)),
        _ => return None,
    })
}
