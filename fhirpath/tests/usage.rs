//! What a program does with a path: read the result, go on from it, and give constants and functions.

#![allow(clippy::unwrap_used)]

use ironfly::{Resource, parse};
use ironfly_fhirpath::{Context, Error, Item, Path};

fn patient() -> Resource {
    let json = r#"{"resourceType":"Patient","id":"p1","active":true,
        "name":[{"use":"official","family":"Chalmers"},{"use":"usual","family":"Windsor"}],
        "link":[{"type":"seealso","other":{"reference":"Patient/p1"}},{"type":"refer","other":{"reference":"RelatedPerson/r1"}}]}"#;
    parse(json).unwrap()
}

fn texts(items: &[Item]) -> Vec<String> {
    items.iter().map(|i| i.text().unwrap().into()).collect()
}

/// As SQL on FHIR has them. https://sql-on-fhir.org/ig/latest/StructureDefinition-ViewDefinition.html
fn keys() -> Context {
    let mut context = Context::new();
    context.function("getResourceKey", 0..=0, |input, _| match input {
        [Item::Resource(resource)] => Ok(resource.get("id").map(Item::from).into_iter().collect()),
        _ => Err("only a resource has a key".into()),
    });
    context.function("getReferenceKey", 0..=1, |input, arguments| {
        let mut keys = Vec::new();
        for item in input {
            let Item::Element(reference) = item else {
                return Err("only a Reference has a key".into());
            };
            let text = reference.get("reference").and_then(|r| r.text());
            if let Some((name, id)) = text.as_ref().and_then(|t| t.split_once('/'))
                && arguments.first().is_none_or(|wanted| *wanted == name)
            {
                keys.push(id.into());
            }
        }
        Ok(keys)
    });
    context
}

#[test]
fn a_result_is_an_element_or_computed() {
    let patient = patient();
    let found = Path::new("name.family")
        .unwrap()
        .evaluate(&patient)
        .unwrap();
    assert!(matches!(found.first(), Some(Item::Element(e)) if e.name() == "family"));
    assert_eq!(texts(&found), ["Chalmers", "Windsor"]);

    let found = Path::new("name.exists()")
        .unwrap()
        .evaluate(&patient)
        .unwrap();
    assert!(matches!(found.as_slice(), [Item::Boolean(true)]));
    assert_eq!(texts(&found), ["true"]);

    let found = Path::new("active").unwrap().evaluate(&patient).unwrap();
    assert_eq!(found.first().unwrap().as_bool(), Some(true));
    let found = Path::new("id").unwrap().evaluate(&patient).unwrap();
    assert_eq!(found.first().unwrap().as_bool(), None);
}

/// The result borrows only the resource, not the path.
#[test]
fn a_path_goes_on_from_what_another_found() {
    let patient = patient();
    let names = Path::new("name").unwrap().evaluate(&patient).unwrap();
    let family = Path::new("family").unwrap();
    let mut families = Vec::new();
    for name in names {
        families.extend(family.evaluate(name).unwrap());
    }
    assert_eq!(texts(&families), ["Chalmers", "Windsor"]);

    let name = patient.get("name").unwrap();
    assert_eq!(texts(&family.evaluate(name).unwrap()), ["Chalmers"]);
    let this = Path::new("$this").unwrap();
    assert_eq!(texts(&this.evaluate("A").unwrap()), ["A"]);
}

#[test]
fn an_error_prints_where_it_is() {
    let error: Error = Path::new("name.trace('x')").unwrap_err();
    assert_eq!(error.to_string(), "5: trace isn't supported");
}

#[test]
fn constants() {
    let mut context = Context::new();
    context.constant("name_use", "usual");
    context.constant("yes", true);
    context.constant("rowIndex", 0);
    let patient = patient();
    let find = |text: &str, context: &Context| {
        let path = Path::new_with(text, context)?;
        path.evaluate_with(&patient, context)
            .map(|items| texts(&items))
    };
    assert_eq!(
        find("name.where(use = %name_use).family", &context).unwrap(),
        ["Windsor"]
    );
    assert_eq!(
        find("name.where(use = %`name_use`).family", &context).unwrap(),
        ["Windsor"]
    );
    assert_eq!(
        find("name.where(use = %'name_use').family", &context).unwrap(),
        ["Windsor"]
    );
    assert_eq!(find("active = %yes", &context).unwrap(), ["true"]);
    assert_eq!(
        find("name[%rowIndex].family", &context).unwrap(),
        ["Chalmers"]
    );
    context.constant("rowIndex", 1);
    assert_eq!(
        find("name[%rowIndex].family", &context).unwrap(),
        ["Windsor"]
    );
    assert_eq!(find("%rowIndex", &context).unwrap(), ["1"]);
    context.constant("rowIndex", -1);
    assert!(find("name[%rowIndex].family", &context).unwrap().is_empty());
}

/// Such as a number that a table maker reads from a view, or a date that a function computes.
#[test]
fn numbers_and_dates() {
    let mut context = Context::new();
    context.constant("limit", Item::Decimal("1.20".into()));
    context.constant("day", Item::Date("yesterday".into()));
    context.function("born", 0..=1, |_, arguments| {
        let date = arguments.first().unwrap_or(&"1974-12-25");
        Ok(vec![Item::Date((*date).into())])
    });
    let patient = patient();
    let find = |text: &str, context: &Context| {
        Path::new_with(text, context)?.evaluate_with(&patient, context)
    };
    let found = find("%limit + 1", &context).unwrap();
    assert!(matches!(found.as_slice(), [Item::Decimal(text)] if text == "2.20"));
    assert_eq!(texts(&find("%limit", &context).unwrap()), ["1.20"]);

    // Before any resource is read, as with a constant that isn't there.
    let error = Path::new_with("photo.where(true = %day)", &context).unwrap_err();
    assert_eq!(error.to_string(), "19: yesterday isn't a date of R4");
    context.constant("day", Item::Date("1974-12".into()));
    let path = Path::new_with("born() > %day", &context).unwrap();
    assert!(path.evaluate_with(&patient, &context).unwrap().is_empty());
    context.constant("day", Item::DateTime("1974-12-24T10:00:00Z".into()));
    assert_eq!(
        texts(&path.evaluate_with(&patient, &context).unwrap()),
        ["true"]
    );
    context.constant("day", Item::Date("1974-13".into()));
    assert_eq!(path.evaluate_with(&patient, &context).unwrap_err().at, 9);
    context.constant("day", Item::Date("1974".into()));
    let error = find("born('tomorrow') = %day", &context).unwrap_err();
    assert_eq!(error.to_string(), "17: tomorrow isn't a date of R4");
    let error = find("born('é').lowBoundary()", &context).unwrap_err();
    assert_eq!(error.to_string(), "11: é isn't a date of R4");
}

/// Constants are checked before, but not what a function returns or where a path starts.
#[test]
fn a_sign_needs_a_number() {
    let mut context = Context::new();
    context.function("bad", 0..=0, |_, _| Ok(vec![Item::Decimal("abc".into())]));
    for path in ["-bad()", "+bad()"] {
        let path = Path::new_with(path, &context).unwrap();
        let error = path.evaluate_with(&patient(), &context).unwrap_err();
        assert_eq!(error.to_string(), "0: abc isn't a decimal, or too large");
    }
    let path = Path::new("-$this").unwrap();
    assert!(path.evaluate(Item::Decimal("1.".into())).is_err());
    let found = path.evaluate(Item::Decimal("1.50".into())).unwrap();
    assert_eq!(texts(&found), ["-1.50"]);
}

/// Also where the path wouldn't get as far: this patient has no photo.
#[test]
fn an_unknown_constant_or_function_is_an_error() {
    let mut context = keys();
    context.constant("name_use", "usual");
    let error = Path::new_with("photo.where(url = %wrong_name)", &context).unwrap_err();
    assert_eq!((error.at, error.message.contains("wrong_name")), (18, true));

    let patient = patient();
    let path = Path::new_with("photo.where(url = %name_use)", &context).unwrap();
    assert!(path.evaluate_with(&patient, &context).unwrap().is_empty());
    assert_eq!(path.evaluate(&patient).unwrap_err().at, 18);
    let path = Path::new_with("photo.where(getResourceKey() = 'x')", &context).unwrap();
    assert_eq!(path.evaluate(&patient).unwrap_err().at, 12);
}

#[test]
fn functions() {
    let context = keys();
    let patient = patient();
    let find = |text: &str| {
        let path = Path::new_with(text, &context)?;
        path.evaluate_with(&patient, &context)
            .map(|items| texts(&items))
    };
    assert_eq!(find("getResourceKey()").unwrap(), ["p1"]);
    assert_eq!(find("link.other.getReferenceKey()").unwrap(), ["p1", "r1"]);
    assert_eq!(find("link.other.getReferenceKey(Patient)").unwrap(), ["p1"]);
    assert_eq!(
        find("link.other.getReferenceKey(Observation)").unwrap(),
        [""; 0]
    );
    assert_eq!(find("photo.getReferenceKey()").unwrap(), [""; 0]);
    assert_eq!(
        find("getResourceKey() = link.other.getReferenceKey(Patient)").unwrap(),
        ["true"]
    );
    // It gets the item that `where` tests.
    assert_eq!(
        find("link.where(other.getReferenceKey() = 'r1').type").unwrap(),
        ["refer"]
    );

    let error = find("name.getResourceKey()").unwrap_err();
    assert_eq!(error.to_string(), "5: only a resource has a key");
    for (path, at) in [
        ("link.other.getReferenceKey(Pateint)", 27),
        ("link.other.getReferenceKey(type)", 27),
        ("link.other.getReferenceKey(true)", 27),
        ("link.other.getReferenceKey(Patient, Group)", 11),
        ("getResourceKey(Patient)", 0),
    ] {
        assert_eq!(Path::new_with(path, &context).unwrap_err().at, at, "{path}");
    }
}

/// The context that evaluates can have another function of the same name. This patient has no photo.
#[test]
fn a_function_never_gets_a_wrong_number_of_arguments() {
    let mut context = Context::new();
    context.function("f", 0..=1, |_, _| Ok(Vec::new()));
    let none = Path::new_with("photo.where(f())", &context).unwrap();
    let one = Path::new_with("f('x')", &context).unwrap();
    context.function("f", 1..=1, |_, arguments| {
        Ok(arguments.iter().map(|a| Item::from(*a)).collect())
    });
    let patient = patient();
    let error = none.evaluate_with(&patient, &context).unwrap_err();
    assert_eq!(error.to_string(), "12: f can't take 0 arguments");
    assert_eq!(
        texts(&one.evaluate_with(&patient, &context).unwrap()),
        ["x"]
    );
}

/// Such as the anonymizer's `nodesByType('HumanName')`, or one that FHIRPath has.
#[test]
fn a_function_takes_text_and_can_replace_one() {
    let mut context = Context::new();
    context.function("trace", 1..=1, |input, arguments| {
        assert_eq!(arguments, ["it's"]);
        Ok(input.to_vec())
    });
    context.function("first", 0..=0, |_, _| Ok(vec!["mine".into()]));
    let patient = patient();
    let path = Path::new_with(r"name.trace('it\'s').family.first()", &context).unwrap();
    assert_eq!(
        texts(&path.evaluate_with(&patient, &context).unwrap()),
        ["mine"]
    );
}

/// A path can be long, but only 100 levels deep: more could overflow the stack.
#[test]
fn deep_and_long_paths() {
    let patient = patient();
    let nested = |levels: usize| format!("{}true{}", "(".repeat(levels), ")".repeat(levels));
    let found = Path::new(&nested(100)).unwrap().evaluate(&patient).unwrap();
    assert_eq!(texts(&found), ["true"]);
    let error = Path::new(&nested(101)).unwrap_err();
    assert_eq!((error.at, error.message.contains("100")), (100, true));
    // An operator of every rank on each level.
    let ranks = " and true or 1 * 1 + 1 < 1 = true)".repeat(100);
    let found = Path::new(&format!("{}true{ranks}", "(".repeat(100)));
    assert_eq!(texts(&found.unwrap().evaluate(&patient).unwrap()), ["true"]);
    assert!(Path::new(&"(".repeat(1_000_000)).is_err());
    assert!(Path::new(&"name[".repeat(1_000_000)).is_err());
    assert!(Path::new(&"where(".repeat(1_000_000)).is_err());

    let long = format!("true{}", " and true".repeat(100_000));
    assert_eq!(
        texts(&Path::new(&long).unwrap().evaluate(&patient).unwrap()),
        ["true"]
    );
    let long = format!("{}1{}", "-".repeat(100_000), " + 1".repeat(100_000));
    assert_eq!(
        texts(&Path::new(&long).unwrap().evaluate(&patient).unwrap()),
        ["100001"]
    );
    let long = format!("name{}.family", ".where(true)".repeat(100_000));
    let found = Path::new(&long).unwrap().evaluate(&patient).unwrap();
    assert_eq!(texts(&found), ["Chalmers", "Windsor"]);
}

/// The main thread has only 1 MB on Windows, and a debug build needs the most.
#[test]
fn the_deepest_paths_fit_the_smallest_stack() {
    // Every operator, a sign and a criterion on each level. The criterion is always true.
    let level = "true or true and true = 1 < 1 + 1 * -1";
    let find = |start: &str, inside: &str, end: &str| {
        let path = format!("{}{inside}{}", start.repeat(100), end.repeat(100));
        let find = move || {
            let found = Path::new(&path).unwrap().evaluate("A").unwrap();
            texts(&found)
        };
        let thread = std::thread::Builder::new().stack_size(1024 * 1024);
        thread.spawn(find).unwrap().join().unwrap()
    };
    let criteria = find(&format!("{level}.where("), "true", ")");
    assert_eq!(criteria, ["true"]);
    assert_eq!(find("1[0 * -", "0", "]"), ["1"]);
}
