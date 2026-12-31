//! `getResourceKey()` and `getReferenceKey(Patient)`, SQL on FHIR's own functions, to join tables.

use ironfly::{Element, Resource};
use ironfly_fhirpath::{Context, Item};
use std::collections::HashMap;

/// The type and the id of the resource with each `fullUrl` in a Bundle.
type Entries = HashMap<String, (String, Option<String>)>;

/// Adds both. References are followed inside `resource`, if it is a Bundle.
pub fn add(context: &mut Context, resource: Option<&Resource>) {
    context.function("getResourceKey", 0..=0, |input, _| {
        let mut keys = Vec::new();
        for item in input {
            let Item::Resource(resource) = item else {
                return Err("only a resource has a key".into());
            };
            keys.extend(resource.get("id").map(Item::from));
        }
        Ok(keys)
    });
    let entries = resource.map(entries).unwrap_or_default();
    context.function("getReferenceKey", 0..=1, move |input, arguments| {
        let wanted = arguments.first().copied();
        if let Some(wanted) = wanted.filter(|name| Resource::new(name).is_err()) {
            return Err(format!("{wanted} isn't a resource"));
        }
        let mut keys = Vec::new();
        for item in input {
            let reference = match item {
                Item::Element(e) if e.type_name() == "Reference" => e.get("reference"),
                _ => return Err("only a Reference has a key".into()),
            };
            let text = reference.and_then(Element::text);
            keys.extend(text.and_then(|text| key(&text, wanted, &entries)));
        }
        Ok(keys)
    });
}

fn entries(bundle: &Resource) -> Entries {
    let entry = |entry: &Element| {
        let url = entry.get("fullUrl")?.text()?.into();
        let resource = entry.get("resource")?.resource()?;
        let id = resource.get("id").and_then(Element::text);
        let name = resource.resource_type().into();
        Some((url, (name, id.map(String::from))))
    };
    bundle.all("entry").filter_map(entry).collect()
}

/// `None` for what isn't supported, as the specification demands.
fn key(text: &str, wanted: Option<&str>, entries: &Entries) -> Option<Item<'static>> {
    let (name, id) = match entries.get(text) {
        Some((name, id)) => (name.as_str(), id.as_deref()?),
        None => split(text)?,
    };
    wanted
        .is_none_or(|wanted| wanted == name)
        .then(|| id.into())
}

/// `Patient` and `23` of `http://x.org/fhir/Patient/23/_history/2`:
/// <https://hl7.org/fhir/R4/references.html#literal>
fn split(text: &str) -> Option<(&str, &str)> {
    let current = text.split("/_history/").next()?;
    let (start, id) = current.rsplit_once('/')?;
    let (base, name) = start.rsplit_once('/').unwrap_or(("", start));
    let is_id = (1..=64).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    let is_base = base.is_empty() || base.starts_with("http://") || base.starts_with("https://");
    // `Patient?identifier=http://x.org/Patient/5` is a search.
    let is_split = is_id && is_base && !text.contains(['?', '#']) && Resource::new(name).is_ok();
    is_split.then_some((name, id))
}
