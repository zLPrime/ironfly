//! Breaks each valid file of `tests/corpus` in known ways, one at a time, and expects exactly the matching error.
//! For example `{"active": true}` becomes `{"active": null}`, which must be `INVALID_TYPE Patient.active`.
//! Without an element, a file is either still valid, or `validate` misses exactly that one. `tests/mutations.cs` checks which.
//! Also puts a wrong type in each reference of R4, and a wrong code in each element with a required value set.
//! Given a folder, also writes the broken files and a `cases.txt` there, for `tests/mutations.cs`.

#![allow(clippy::indexing_slicing, clippy::string_slice, clippy::unwrap_used)]

use ironfly::Element;
use meta::{Definition, Type, ValueSet};
use serde_json::{from_str, value::RawValue};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[allow(dead_code)] // Only the parser uses the rest.
#[path = "../src/meta.rs"]
mod meta;

const REMOVED: &str = "removed";
const R4: &str = "meta/r4.txt";

struct Mutant {
    /// Such as `null`.
    kind: &'static str,
    json: String,
    /// Such as `INVALID_TYPE Patient.active`.
    expect: String,
    /// Where the file is broken, such as `Patient.active`.
    place: String,
}

fn main() -> ExitCode {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let folder = std::env::args().nth(1).map(PathBuf::from);
    if let Some(folder) = &folder {
        fs::create_dir_all(folder).unwrap();
    }
    let mut failed = 0;
    let mut seen = HashSet::new();
    let mut cases = String::new();
    let list = fs::read_to_string(corpus.join("cases.txt")).unwrap();
    let valid = list.lines().filter_map(|line| {
        let fields: Vec<_> = line.split('|').map(str::trim).collect();
        match fields[..] {
            // Another array would go over the limit.
            [file, "ok", ..] if !file.starts_with("limit/") => Some(file),
            _ => None,
        }
    });
    let mutants = valid.map(|file| {
        let json = fs::read_to_string(corpus.join(file)).unwrap();
        (file, mutate(&json))
    });
    for (file, mutants) in mutants.chain([(R4, definitions())]) {
        for mutant in mutants {
            // The same mistake at the same place, in another file or item, tells nothing new.
            let place = mutant.place.replace(|c: char| c.is_ascii_digit(), "");
            if !seen.insert((mutant.kind, place)) {
                continue;
            }
            let result = ironfly::parse(&mutant.json).and_then(|r| r.validate());
            let got = match result {
                Ok(()) => "ok".into(),
                Err(errors) => {
                    // Those of `definitions` lack every other element.
                    let errors = errors
                        .iter()
                        .filter(|e| file != R4 || e.category != ironfly::Category::MissingElement);
                    let errors = errors.map(|e| format!("{} {}", e.category, e.path));
                    errors.collect::<Vec<_>>().join(", ")
                }
            };
            let got = if got.is_empty() { "ok".into() } else { got };
            // Without its coding, a CodeableConcept has no code of its value set.
            let concept = mutant.place.split(".coding").next().unwrap();
            let is_optional =
                mutant.kind == REMOVED && (got == "ok" || got == format!("INVALID_CODE {concept}"));
            if got != mutant.expect && !is_optional {
                failed += 1;
                println!(
                    "FAIL  {file} {}: expected {}, got {got}",
                    mutant.kind, mutant.expect
                );
            }
            if let Some(folder) = &folder {
                let name = format!("{}-{}.json", mutant.kind, seen.len());
                fs::write(folder.join(&name), &mutant.json).unwrap();
                let expect = got.trim_end();
                cases += &format!("{name} | {expect} | {file} | {}\n", mutant.kind);
            }
        }
    }
    if let Some(folder) = folder {
        fs::write(folder.join("cases.txt"), cases).unwrap();
    }
    println!("\n{} passed, {failed} failed", seen.len() - failed);
    ExitCode::from(u8::from(failed > 0))
}

/// Each reference and code in `meta/r4.txt`, in the smallest resource that has it, with a value it doesn't allow.
/// And each value that one allows, all in one Bundle.
fn definitions() -> Vec<Mutant> {
    let types: BTreeMap<&str, Type> = meta::load().into_iter().collect();
    let is_resource = |t: &Type| t.is_resource && !t.is_abstract;
    let names: Vec<_> = types.iter().filter(|(_, t)| is_resource(t)).collect();
    // Where each type is: the elements that lead to it from a resource. An extension would need a url.
    let mut places: Vec<_> = names.iter().map(|(n, _)| (**n, vec![], **n)).collect();
    let mut seen = HashSet::from(["Extension"]);
    let mut mutants = Vec::new();
    let (mut codes, mut targets) = (Vec::new(), Vec::new());
    let mut i = 0;
    while let Some((resource, path, type_name)) = places.get(i).cloned() {
        i += 1;
        for definition in &types[type_name].elements {
            let path = [path.as_slice(), &[definition]].concat();
            let name = definition.type_name;
            let value_set = meta::value_set(definition.allowed);
            // Those of an open one, such as MIME types, are for `validate_with`.
            let listed = value_set.filter(|v| v.url.is_none());
            if name == "Reference" && !definition.allowed.is_empty() {
                let allowed: Vec<_> = definition.allowed.split('|').collect();
                let (wrong, _) = names.iter().find(|(n, _)| !allowed.contains(n)).unwrap();
                let reference = |name: &str| format!(r#"{{"reference":"{name}/1"}}"#);
                let right = allowed.iter().map(|name| reference(name));
                targets.extend(right.map(|r| holding(resource, &path, &r)));
                let wrong = reference(wrong);
                mutants.push(wrong_value("wrong-target", resource, &path, &wrong));
            } else if let Some(ValueSet { systems, .. }) = listed {
                let value = |system: &str, code: &str| match name {
                    "code" => format!(r#""{code}""#),
                    _ => format!(r#"{{"coding":[{{"system":"{system}","code":"{code}"}}]}}"#),
                };
                for system in systems {
                    let right = system[1..].iter().map(|code| value(system[0], code));
                    codes.extend(right.map(|r| holding(resource, &path, &r)));
                }
                let kind = if name == "code" {
                    "wrong-code"
                } else {
                    "wrong-concept"
                };
                let wrong = value(systems[0][0], "ironfly");
                mutants.push(wrong_value(kind, resource, &path, &wrong));
            }
            if types.get(name).is_some_and(|t| !t.is_resource) && seen.insert(name) {
                places.push((resource, path, name));
            }
        }
    }
    for (kind, resources) in [("right-codes", codes), ("right-targets", targets)] {
        let entries = resources.iter().map(|r| format!(r#"{{"resource":{r}}}"#));
        let entries = entries.collect::<Vec<_>>().join(",");
        mutants.push(Mutant {
            kind,
            json: format!(r#"{{"resourceType":"Bundle","type":"collection","entry":[{entries}]}}"#),
            expect: "ok".into(),
            place: String::new(),
        });
    }
    mutants
}

fn wrong_value(kind: &'static str, resource: &str, path: &[&Definition], value: &str) -> Mutant {
    let steps = path.iter().map(|d| match d.repeats {
        true => format!(".{}[0]", d.name),
        false => format!(".{}", d.name),
    });
    let at = format!("{resource}{}", steps.collect::<String>());
    let category = match kind {
        "wrong-target" => "INVALID_REFERENCE",
        _ => "INVALID_CODE",
    };
    // By its name in JSON, as `valueCount.comparator` and `valueDistance.comparator` are both at `value[x].comparator`.
    let names = path.iter().map(|d| format!(".{}", d.json_name));
    Mutant {
        kind,
        json: holding(resource, path, value),
        expect: format!("{category} {at}"),
        place: format!("{resource}{}", names.collect::<String>()),
    }
}

/// A resource with only `value`, at `path`.
fn holding(resource: &str, path: &[&Definition], value: &str) -> String {
    let inside = path.iter().rev().fold(value.to_string(), |json, d| {
        let json = if d.repeats { format!("[{json}]") } else { json };
        format!(r#"{{"{}":{json}}}"#, d.json_name)
    });
    format!(r#"{{"resourceType":"{resource}",{}"#, &inside[1..])
}

fn mutate(json: &str) -> Vec<Mutant> {
    let resource = ironfly::parse(json).unwrap();
    let root: &RawValue = from_str(json).unwrap();
    let mut mutants = Mutants {
        json,
        found: Vec::new(),
    };
    let root = root.get();
    mutants.add(
        "cut-off",
        root,
        &root[..root.len() - 1],
        "MALFORMED_JSON",
        "",
    );
    let children: Vec<_> = resource.children().collect();
    mutants.object(root, resource.resource_type(), "", &children);
    mutants.found
}

struct Mutants<'a> {
    json: &'a str,
    found: Vec<Mutant>,
}

impl<'a> Mutants<'a> {
    /// Replaces `part`, a slice of the file.
    fn add(&mut self, kind: &'static str, part: &str, new: &str, category: &str, path: &str) {
        let start = part.as_ptr() as usize - self.json.as_ptr() as usize;
        let (before, after) = (&self.json[..start], &self.json[start + part.len()..]);
        self.found.push(Mutant {
            kind,
            json: format!("{before}{new}{after}"),
            expect: format!("{category} {path}"),
            place: path.into(),
        });
    }

    /// `parent` is the path of a nested resource or an element, or empty at the root.
    fn object(&mut self, json: &'a str, path: &str, parent: &str, children: &[&Element]) {
        let fields: BTreeMap<String, &RawValue> = from_str(json).unwrap();
        let inside = &json[1..];
        let unknown = format!(r#"{{"ironfly":1,{inside}"#);
        self.add(
            "unknown",
            json,
            &unknown,
            "UNKNOWN_ELEMENT",
            &format!("{path}.ironfly"),
        );
        for (key, value) in &fields {
            let value = value.get();
            let duplicate = match key.as_str() {
                "resourceType" => "duplicate-resource-type",
                _ => "duplicate-key",
            };
            let twice = format!(r#"{{"{key}":{value},{inside}"#);
            self.add(duplicate, json, &twice, "DUPLICATE_KEY", "");
            // DUPLICATE_KEY has no path.
            self.found.last_mut().unwrap().place = format!("{path}.{key}");
            if key == "resourceType" {
                let at = format!("{parent}.resourceType");
                self.add(
                    "null-resource-type",
                    value,
                    "null",
                    "INVALID_TYPE",
                    at.trim_start_matches('.'),
                );
                let at = if parent.is_empty() { "Ironfly" } else { parent };
                self.add(
                    "unknown-resource",
                    value,
                    r#""Ironfly""#,
                    "UNKNOWN_RESOURCE",
                    at,
                );
                continue;
            }
            let name = key.trim_start_matches('_');
            let items: Vec<_> = children.iter().copied().filter(|c| is(c, name)).collect();
            self.removed(json, path, name, items[0].name(), &fields);
            let path = format!("{path}.{}", items[0].name());
            let twin = match key.strip_prefix('_') {
                Some(name) => fields.get(name),
                None => fields.get(&format!("_{key}")),
            };
            self.field(value, &path, twin.is_some(), &items, key.starts_with('_'));
        }
    }

    /// Without an element, both its value and its metadata. Not if that breaks another rule.
    /// `key` is its name in JSON, such as `valueQuantity` for `value[x]`.
    fn removed(
        &mut self,
        json: &str,
        path: &str,
        key: &str,
        name: &str,
        fields: &BTreeMap<String, &RawValue>,
    ) {
        let others = fields
            .iter()
            .filter(|(k, _)| k.trim_start_matches('_') != key);
        let others: Vec<_> = others
            .map(|(key, value)| format!(r#""{key}":{value}"#))
            .collect();
        let last = path.rsplit('.').next().unwrap();
        let is_extension = last.starts_with("extension[") || last.starts_with("modifierExtension[");
        if !others.is_empty() && !is_extension {
            let new = format!("{{{}}}", others.join(","));
            self.add(
                REMOVED,
                json,
                &new,
                "MISSING_ELEMENT",
                &format!("{path}.{name}"),
            );
        }
    }

    /// `has_twin` if both `given` and `_given` are there.
    fn field(
        &mut self,
        json: &'a str,
        path: &str,
        has_twin: bool,
        items: &[&Element],
        is_metadata: bool,
    ) {
        self.add("null", json, "null", "INVALID_TYPE", path);
        if !json.starts_with('[') {
            self.add(
                "array",
                json,
                &format!("[{json}]"),
                "INVALID_CARDINALITY",
                path,
            );
            self.item(json, path, items[0], is_metadata);
            return;
        }
        self.add("empty-array", json, "[]", "EMPTY_ELEMENT", path);
        let values: Vec<&RawValue> = from_str(json).unwrap();
        self.add(
            "no-array",
            json,
            values[0].get(),
            no_array(values[0].get()),
            path,
        );
        for (i, (value, item)) in values.iter().zip(items).enumerate() {
            let path = format!("{path}[{i}]");
            if value.get() == "null" {
                continue;
            }
            if !has_twin {
                self.add("null-item", value.get(), "null", "INVALID_TYPE", &path);
            }
            self.item(value.get(), &path, item, is_metadata);
        }
    }

    fn item(&mut self, json: &'a str, path: &str, element: &Element, is_metadata: bool) {
        let nested = element.resource();
        if !json.starts_with('{') {
            let other = if json.starts_with('"') { "1" } else { r#""1""# };
            self.add("other-type", json, other, "INVALID_TYPE", path);
            if json.starts_with('"') {
                self.add("empty-string", json, r#""""#, "INVALID_PRIMITIVE", path);
            }
            return;
        }
        let empty = match nested {
            Some(_) => "MISSING_RESOURCE_TYPE",
            None => "EMPTY_ELEMENT",
        };
        self.add("empty-object", json, "{}", empty, path);
        self.add("other-type", json, r#""1""#, "INVALID_TYPE", path);
        match nested {
            Some(resource) => {
                self.object(json, path, path, &resource.children().collect::<Vec<_>>())
            }
            None => self.object(json, path, path, &element.children().collect::<Vec<_>>()),
        }
        if element.type_name() == "Extension" && !is_metadata {
            self.extension(json, path);
        }
    }

    fn extension(&mut self, json: &str, path: &str) {
        let fields: BTreeMap<String, &RawValue> = from_str(json).unwrap();
        let others = fields.iter().filter(|(key, _)| *key != "url");
        let others: Vec<_> = others
            .map(|(key, value)| format!(r#""{key}":{}"#, value.get()))
            .collect();
        self.add(
            "no-url",
            json,
            &format!("{{{}}}", others.join(",")),
            "INVALID_EXTENSION",
            path,
        );
        let url = fields["url"].get();
        self.add(
            "only-url",
            json,
            &format!(r#"{{"url":{url}}}"#),
            "INVALID_EXTENSION",
            path,
        );
    }
}

fn no_array(item: &str) -> &'static str {
    if item == "null" {
        "INVALID_TYPE"
    } else {
        "INVALID_CARDINALITY"
    }
}

/// Whether `name` is the element's name in JSON, such as `valueQuantity` for `value[x]`.
fn is(element: &Element, name: &str) -> bool {
    let Some(prefix) = element.name().strip_suffix("[x]") else {
        return element.name() == name;
    };
    let type_name = name.strip_prefix(prefix).unwrap_or_default();
    !type_name.is_empty() && type_name.eq_ignore_ascii_case(element.type_name())
}
