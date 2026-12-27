//! The rules of data types, and of every resource. Each line is the FHIRPath of the rule with this name in
//! <https://hl7.org/fhir/R4/conformance-rules.html#constraints>, written in Rust.

use crate::{
    dates,
    tree::{Node, Place},
    xhtml,
};
use ironfly::Element;
use std::{cmp::Ordering, collections::HashSet};

const UCUM: &str = "http://unitsofmeasure.org";

/// `None` if the rule isn't one of these.
pub fn holds(key: &str, place: &Place) -> Option<bool> {
    let n = place.node;
    let resource = Node::Resource(place.resource);
    let number = |path: &str| n.element(path).and_then(Element::as_f64);
    Some(match key {
        "ele-1" => !n.value().is_empty() || n.children().iter().any(|(name, _)| *name != "id"),
        "ext-1" => n.has("extension") != n.has("value[x]"),

        // No unit, or one of UCUM. A number needs a code.
        "age-1" => is_ucum(n) && number("value").is_none_or(|value| value > 0.0),
        "cnt-3" => {
            is_ucum(n) && (!n.has("code") || n.is("code", &["1"])) && !n.text("value").contains('.')
        }
        "dis-1" => is_ucum(n),
        "drt-1" => !n.has("code") || n.is("system", &[UCUM]) && n.has("value"),
        // `rules.txt` has it at each SimpleQuantity, such as `Range.low`, as `type_name()` is only `Quantity`.
        "sqty-1" => !n.has("comparator"),
        "qty-3" => !n.has("code") || n.has("system"),
        "rng-2" => {
            let is_same =
                |name: &str| n.text(&format!("low.{name}")) == n.text(&format!("high.{name}"));
            let (low, high) = (number("low.value"), number("high.value"));
            // `unit` is only for people, so it counts only without a code.
            let is_same_unit = n.has("low.code") || is_same("unit");
            let is_comparable = is_same("system") && is_same("code") && is_same_unit;
            !is_comparable || low.zip(high).is_none_or(|(low, high)| low <= high)
        }
        "rat-1" => {
            n.has("numerator") == n.has("denominator") && n.has_any(&["numerator", "extension"])
        }

        "per-1" => is_ordered(n, "start", "end"),
        "tim-1" => !n.has("duration") || n.has("durationUnit"),
        "tim-2" => !n.has("period") || n.has("periodUnit"),
        "tim-4" => number("duration").is_none_or(|value| value >= 0.0),
        "tim-5" => number("period").is_none_or(|value| value >= 0.0),
        "tim-6" => !n.has("periodMax") || n.has("period"),
        "tim-7" => !n.has("durationMax") || n.has("duration"),
        "tim-8" => !n.has("countMax") || n.has("count"),
        "tim-9" => {
            let is_meal = |when: &Node| ["C", "CM", "CD", "CV"].contains(&&*when.value());
            !n.has("offset") || n.has("when") && !n.all("when").iter().any(is_meal)
        }
        "tim-10" => !n.has("timeOfDay") || !n.has("when"),

        "att-1" => !n.has("data") || n.has("contentType"),
        "cpt-2" => !n.has("value") || n.has("system"),
        "drq-1" | "drq-2" => n.has("path") != n.has("searchParam"),
        "exp-1" => n.has_any(&["expression", "reference"]),
        "trd-1" => !n.has("data") || !n.has("timing[x]"),
        "trd-2" => !n.has("condition") || n.has("data"),
        "trd-3" => match &*n.text("type") {
            "named-event" => n.has("name"),
            "periodic" => n.has("timing[x]"),
            kind => !kind.starts_with("data-") || n.has("data"),
        },
        "txt-1" => xhtml::is_allowed(&n.value()),
        "txt-2" => xhtml::has_content(&n.value()),

        "ref-1" => match n.text("reference").strip_prefix('#') {
            // `#` alone is the resource around: https://hl7.org/fhir/R4/references.html#contained
            None | Some("") => true,
            Some(id) => place.contained.contains_key(id),
        },
        "dom-2" => !n.has("contained.contained"),
        "dom-3" => {
            let local = local_references(resource);
            n.all("contained").iter().all(|contained| {
                local.contains(&format!("#{}", contained.text("id")))
                    || local_references(*contained).contains("#")
            })
        }
        "dom-4" => !n.has("contained.meta.versionId") && !n.has("contained.meta.lastUpdated"),
        "dom-5" => !n.has("contained.meta.security"),
        // "Contained resources do not have narrative": https://hl7.org/fhir/R4/domainresource-definitions.html#DomainResource.text
        "dom-6" => n.has("text.div") || !std::ptr::eq(place.resource, place.root),
        _ => return None,
    })
}

fn is_ucum(n: Node) -> bool {
    (n.has("code") || !n.has("value")) && (!n.has("system") || n.is("system", &[UCUM]))
}

/// Also if one is missing, or if their precision leaves it open.
pub fn is_ordered(n: Node, first: &str, second: &str) -> bool {
    let dates = n.element(first).zip(n.element(second));
    dates.and_then(|(a, b)| dates::compare(a, b)) != Some(Ordering::Greater)
}

/// Each `#m1` in it: in a Reference, or as a `canonical`, `uri` or `url`.
fn local_references(n: Node) -> HashSet<String> {
    let is_link = |(name, node): &(&str, Node)| {
        *name == "reference" || ["canonical", "uri", "url"].contains(&node.type_name())
    };
    let links = n.descendants().into_iter().filter(is_link);
    let links = links.map(|(_, node)| node.value().into_owned());
    links.filter(|link| link.starts_with('#')).collect()
}
