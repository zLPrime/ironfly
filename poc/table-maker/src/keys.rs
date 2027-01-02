//! `getResourceKey()` and `getReferenceKey(Patient)`, SQL on FHIR's own functions, to join tables.

use ironfly::{Element, Resource};
use ironfly_fhirpath::{Context, Item, Path};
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
            let id = resource.get("id").and_then(Element::text);
            // Not the element: its type is `id`, but both functions have to give the same one.
            keys.extend(id.map(|id| Item::from(&*id)));
        }
        Ok(keys)
    });
    let entries = resource.map(entries).unwrap_or_default();
    context.function("getReferenceKey", 0..=1, move |input, arguments| {
        let wanted = arguments.first().copied();
        // `new_with` refuses `Pateint`, but not `'Pateint'`.
        if let Some(name) = wanted
            && Path::new(&format!("ofType({name})")).is_err()
        {
            return Err(format!("R4 has no type {name}"));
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
    let mut entries = Entries::new();
    for entry in bundle.all("entry") {
        let url = entry.get("fullUrl").and_then(Element::text);
        let resource = entry.get("resource").and_then(Element::resource);
        let Some((url, resource)) = url.zip(resource) else {
            continue;
        };
        let id = resource.get("id").and_then(Element::text);
        let new = (resource.resource_type().into(), id.map(String::from));
        let known = entries.entry(url.into()).or_insert_with(|| new.clone());
        // It could be either.
        if *known != new {
            known.1 = None;
        }
    }
    entries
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
    let is_id = |id: &str| {
        let is_allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '.';
        (1..=64).contains(&id.len()) && id.chars().all(is_allowed)
    };
    let (current, version) = text.split_once("/_history/").unwrap_or((text, "1"));
    let (start, id) = current.rsplit_once('/')?;
    let (is_base, name) = match start.rsplit_once('/') {
        None => (true, start),
        Some((base, name)) => {
            let is_url = base.starts_with("http://") || base.starts_with("https://");
            (is_url && !base.ends_with('/'), name)
        }
    };
    // `http://x.org/Patient?identifier=http://x.org/Patient/5` is a search.
    let is_split = is_base && !start.contains(['?', '#']) && is_id(id) && is_id(version);
    (is_split && Resource::new(name).is_ok()).then_some((name, id))
}
