//! Finds every element with its path, as Ironfly's API can't yet: see "API requests" in `docs/plan.md`.

use ironfly::{Element, Resource};

/// Every element, also inside others but not in nested resources, with its path as `Resource::set` takes it.
pub fn walk(resource: &Resource) -> Vec<(String, &Element)> {
    let mut found = Vec::new();
    if let Ok(mut empty) = Resource::new(resource.resource_type()) {
        inside(resource.children(), "", "", &mut empty, &mut found);
    }
    found
}

/// `start` is the path before them, such as `value[x].`, and `asked` the same as `empty` knows it, `valueQuantity.`.
fn inside<'a>(
    elements: impl Iterator<Item = &'a Element>,
    start: &str,
    asked: &str,
    empty: &mut Resource,
    found: &mut Vec<(String, &'a Element)>,
) {
    let elements: Vec<_> = elements.collect();
    for items in elements.chunk_by(|a, b| a.name() == b.name()) {
        let Some(first) = items.first() else { continue };
        // `name[0]` but `birthDate`. Only asking for an item tells: it is an error if the element doesn't repeat.
        let mut asked = format!("{asked}{}", json_name(first));
        let repeats = empty.remove(&format!("{asked}[0]")).is_ok();
        asked.push_str(if repeats { "[0]." } else { "." });
        for (i, element) in items.iter().enumerate() {
            let mut path = format!("{start}{}", element.name());
            if repeats {
                path.push_str(&format!("[{i}]"));
            }
            let start = format!("{path}.");
            found.push((path, *element));
            inside(element.children(), &start, &asked, empty, found);
        }
    }
}

/// `valueQuantity` for `value[x]`.
fn json_name(element: &Element) -> String {
    match element.name().strip_suffix("[x]") {
        Some(name) => {
            let (first, rest) = element.type_name().split_at(1);
            format!("{name}{}{rest}", first.to_uppercase())
        }
        None => element.name().into(),
    }
}

#[test]
#[allow(clippy::unwrap_used)]
fn only_what_repeats_has_an_index() {
    let json = r#"{"resourceType":"Observation","contained":[{"resourceType":"Patient","id":"1"}],"performer":[{"display":"A"},{"display":"B"}],"valueCodeableConcept":{"coding":[{"code":"C"}]},"_status":{"extension":[{"url":"http://example.org/x","valueString":"D"}]}}"#;
    let observation = ironfly::parse(json).unwrap();
    let paths: Vec<_> = walk(&observation).into_iter().map(|(p, _)| p).collect();
    assert_eq!(
        paths,
        [
            "contained[0]", // Not what is inside it.
            "performer[0]",
            "performer[0].display",
            "performer[1]",
            "performer[1].display",
            "value[x]",
            "value[x].coding[0]",
            "value[x].coding[0].code",
            "status",
            "status.extension[0]",
            "status.extension[0].url",
            "status.extension[0].value[x]",
        ]
    );
}
