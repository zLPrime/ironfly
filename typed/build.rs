//! Writes a class for each type in `meta/r4.txt` that isn't abstract. `docs/spec.md` shows what for.

#![allow(clippy::indexing_slicing)] // A panic here only stops the build.

use meta::{Definition, Type};
use std::{env, error::Error, fs, path::Path};

#[allow(dead_code)] // Only the parser uses the rest.
#[path = "../src/meta.rs"]
mod meta;

fn main() -> Result<(), Box<dyn Error>> {
    // Cargo also runs this again when `r4.txt` changes, because `meta.rs` includes it.
    println!("cargo::rerun-if-changed=build.rs");
    let types = meta::load().into_iter();
    let mut types: Vec<_> = types.filter(|(_, t)| !t.is_abstract).collect();
    types.sort_by_key(|(name, _)| *name); // A HashMap has another order each time.
    let code: String = types.iter().map(|(name, t)| class(name, t)).collect();
    fs::write(Path::new(&env::var("OUT_DIR")?).join("classes.rs"), code)?;
    Ok(())
}

fn class(name: &str, t: &Type) -> String {
    let class = class_name(name);
    let (source, found_by) = match t.is_resource {
        true => ("Resource", "resource_type"),
        false => ("Element", "type_name"),
    };
    let mut methods = format!(
        "/// The generic data it reads.
        pub fn generic(&self) -> &'a {source} {{ self.0 }}
        /// A new one, without elements.
        pub fn new() -> New<Self> {{ New::empty() }}\n"
    );
    // An element of a nested type, such as `Patient.contact`, only tells its base type.
    if !name.contains('.') {
        methods += &format!(
            "/// `None` if it is another type.
            pub fn read(generic: &'a {source}) -> Option<Self> {{
                (generic.{found_by}() == \"{name}\").then_some(Self(generic))
            }}\n"
        );
    }
    let mut enums = String::new();
    for types in t.elements.chunk_by(|a, b| a.name == b.name) {
        methods += &reader(&class, types);
        enums += &choice(&class, types).unwrap_or_default();
    }
    let mut setters: String = t.elements.iter().map(setter).collect();
    let children: String = t.elements.iter().map(child).collect();
    let mut fits = String::new();
    match t.is_resource {
        true => {
            methods += &format!(
                "/// To change it. `None` if it is another type.
                pub fn edit<'e>(resource: impl Into<Edit<'e, Resource>>) -> Option<Edit<'e, Self>> {{
                    resource.into().of_type(\"{name}\")
                }}\n"
            );
            setters += &format!(
                "/// The resource, or every error in it.
                pub fn build(self) -> Result<Resource, Vec<Error>> {{
                    Resource::from_object(\"{name}\", self.object)
                }}\n"
            )
        }
        false => fits = format!("impl ValueOf<{class}<'_>> for New<{class}<'_>> {{}}\n"),
    }
    format!(
        "/// R4's `{name}`.
        #[derive(Clone, Copy, Debug)]
        pub struct {class}<'a>(pub(crate) &'a {source});
        impl<'a> {class}<'a> {{\n{methods}}}
        impl New<{class}<'_>> {{\n{setters}}}
        impl Edit<'_, {class}<'_>> {{\n{children}}}\n{fits}{enums}"
    )
}

/// The method that reads an element, which has several types if it is a choice.
fn reader(class: &str, types: &[Definition]) -> String {
    let Definition {
        name,
        type_name,
        repeats,
        ..
    } = &types[0];
    if let Some(base) = name.strip_suffix("[x]") {
        assert!(!repeats, "{class}.{name}: no choice repeats in R4");
        let (method, choice) = (method_name(base), choice_name(class, base));
        let arm = |d: &Definition| {
            let (variant, class) = (upper(d.type_name), class_of(d));
            format!("\"{}\" => {choice}::{variant}({class}(e)),\n", d.type_name)
        };
        let arms: String = types.iter().map(arm).collect();
        // The parser accepts no other type.
        return format!(
            "/// `{name}`
            pub fn {method}(&self) -> Option<{choice}<'a>> {{
                let e = self.0.get(\"{name}\")?;
                Some(match e.type_name() {{\n{arms}_ => return None,\n}})
            }}\n"
        );
    }
    let (item, all, get, read) = match class_of(&types[0]) {
        class if class == "Resource" => (
            "&'a Resource".into(),
            "filter_map",
            "and_then",
            "Element::resource".into(),
        ),
        class => (format!("{class}<'a>"), "map", "map", class),
    };
    let (result, body) = match repeats {
        true => (
            format!("impl Iterator<Item = {item}> + use<'a>"),
            format!("all(\"{name}\").{all}({read})"),
        ),
        false => (
            format!("Option<{item}>"),
            format!("get(\"{name}\").{get}({read})"),
        ),
    };
    let method = method_name(name);
    format!(
        "/// `{name}`: `{type_name}`
        pub fn {method}(&self) -> {result} {{ self.0.{body} }}\n"
    )
}

/// The enum of a choice's types.
fn choice(class: &str, types: &[Definition]) -> Option<String> {
    let name = types[0].name;
    let choice = choice_name(class, name.strip_suffix("[x]")?);
    let variant = |d: &Definition| {
        let (variant, class) = (upper(d.type_name), class_of(d));
        format!("/// `{}`\n{variant}({class}<'a>),\n", d.json_name)
    };
    let variants: String = types.iter().map(variant).collect();
    Some(format!(
        "/// The types of `{name}` in [`{class}`].
        #[derive(Clone, Copy, Debug)]
        pub enum {choice}<'a> {{\n{variants}}}\n"
    ))
}

/// The method of `New` that gives an element its value, such as `value_quantity`.
fn setter(d: &Definition) -> String {
    let Definition {
        json_name,
        type_name,
        ..
    } = d;
    let (method, value) = (method_name(json_name), format!("ValueOf<{}>", tag(d)));
    let (value, input) = match d.repeats {
        true => (
            format!("impl IntoIterator<Item = impl {value}>"),
            "items(value)",
        ),
        false => (format!("impl {value}"), "value"),
    };
    format!(
        "/// `{json_name}`: `{type_name}`
        pub fn {method}(self, value: {value}) -> Self {{ self.with(\"{json_name}\", {input}) }}\n"
    )
}

/// The method of `Edit` that leads to an element inside, such as `value_quantity`.
fn child(d: &Definition) -> String {
    let Definition {
        json_name,
        type_name,
        ..
    } = d;
    let (method, tag) = (method_name(json_name), tag(d));
    let handle = if d.repeats { "Many" } else { "Edit" };
    format!(
        "/// `{json_name}`: `{type_name}`
        pub fn {method}(&mut self) -> {handle}<'_, {tag}> {{ {handle}::child(self, \"{json_name}\") }}\n"
    )
}

/// What tells `New` and `Edit` which values fit an element.
fn tag(d: &Definition) -> String {
    match class_of(d) {
        class if class == "Resource" => class,
        class => format!("{class}<'static>"),
    }
}

/// The class that reads an element. Primitives share a few.
fn class_of(d: &Definition) -> String {
    match d.type_name {
        "boolean" => "Boolean".into(),
        "integer" | "positiveInt" | "unsignedInt" => "Integer".into(),
        "decimal" => "Decimal".into(),
        "date" | "dateTime" | "instant" => "Date".into(),
        "time" => "TimeOfDay".into(),
        t if !t.starts_with(char::is_lowercase) => class_name(t),
        _ if d.metadata_name.is_none() => "PlainText".into(), // Such as `Patient.id`.
        _ => "Text".into(),
    }
}

/// `Patient.contact` is `PatientContact`.
fn class_name(type_name: &str) -> String {
    type_name.split('.').map(upper).collect()
}

/// `value[x]` of an Observation is an `ObservationValue`.
fn choice_name(class: &str, base: &str) -> String {
    format!("{class}{}", upper(base))
}

fn upper(word: &str) -> String {
    let (first, rest) = word.split_at(1);
    first.to_uppercase() + rest
}

/// `birthDate` is `birth_date`, and `type` is `r#type`.
fn method_name(name: &str) -> String {
    let mut snake = String::new();
    let mut is_after_lower = false;
    for c in name.chars() {
        if c.is_uppercase() && is_after_lower {
            snake.push('_');
        }
        is_after_lower = !c.is_uppercase();
        snake.extend(c.to_lowercase());
    }
    match snake.as_str() {
        "abstract" | "for" | "ref" | "type" | "use" => format!("r#{snake}"),
        _ => snake,
    }
}
