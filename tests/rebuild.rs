//! Builds each valid file of `tests/corpus` again from code, and edits it at every path.

#![allow(clippy::unwrap_used)]

use ironfly::{Input, Object, Resource};
use same_json::same_json;
use serde_json::{from_str, value::RawValue};
use std::{collections::BTreeMap, fs, path::Path};

mod same_json;

type Fields<'a> = BTreeMap<String, &'a RawValue>;

/// Code can't write an array of only `null`, which says nothing.
const ONLY_NULLS: [&str; 2] = [
    "metadata/array-null-metadata.json",
    "metadata/array-null-value.json",
];

/// The name and JSON of each.
fn valid_files() -> Vec<(String, String)> {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let cases = fs::read_to_string(corpus.join("cases.txt")).unwrap();
    let files = cases.lines().filter_map(|line| {
        let mut fields = line.split('|').map(str::trim);
        let (file, expect) = (fields.next()?, fields.next()?);
        let json = (expect == "ok").then(|| fs::read_to_string(corpus.join(file)).unwrap())?;
        Some((file.into(), json))
    });
    files.collect()
}

#[derive(Default)]
struct Walk<'a> {
    /// Each element and item, such as `name`, `name[0]` and `name[0].given`.
    paths: Vec<String>,
    /// Metadata of a primitive that also has a value. An `Object` can't hold both, so it is set later.
    metadata: Vec<(String, &'a RawValue)>,
}

impl<'a> Walk<'a> {
    fn fields(&mut self, fields: &Fields<'a>, prefix: &str) -> Vec<(String, Input)> {
        let mut inputs = Vec::new();
        let names = fields.keys().map(|key| key.trim_start_matches('_'));
        let mut names: Vec<_> = names.filter(|n| *n != "resourceType").collect();
        names.sort();
        names.dedup();
        for name in names {
            let path = format!("{prefix}{name}");
            let value = fields.get(name).copied();
            let metadata = fields.get(&format!("_{name}")).copied();
            inputs.push((name.into(), self.element(value, metadata, path)));
        }
        inputs
    }

    fn element(
        &mut self,
        value: Option<&'a RawValue>,
        metadata: Option<&'a RawValue>,
        path: String,
    ) -> Input {
        self.paths.push(path.clone());
        let items = |json: Option<&'a RawValue>| from_str::<Vec<&RawValue>>(json?.get()).ok();
        let (values, metadatas) = (items(value), items(metadata));
        if values.is_none() && metadatas.is_none() {
            return self.item(value, metadata, path);
        }
        let (values, metadatas) = (values.unwrap_or_default(), metadatas.unwrap_or_default());
        let inputs = (0..values.len().max(metadatas.len())).map(|i| {
            let path = format!("{path}[{i}]");
            self.paths.push(path.clone());
            let get = |items: &[&'a RawValue]| items.get(i).copied().filter(|j| j.get() != "null");
            self.item(get(&values), get(&metadatas), path)
        });
        inputs.collect::<Vec<_>>().into()
    }

    fn item(
        &mut self,
        value: Option<&'a RawValue>,
        metadata: Option<&'a RawValue>,
        path: String,
    ) -> Input {
        let both = value.and(metadata);
        self.metadata.extend(both.map(|json| (path.clone(), json)));
        let json = value.or(metadata).unwrap().get();
        if let Ok(fields) = from_str::<Fields>(json) {
            let inputs = self.fields(&fields, &format!("{path}."));
            if let Some(name) = fields.get("resourceType") {
                let mut resource = Resource::new(&from_str::<String>(name.get()).unwrap()).unwrap();
                for (name, input) in inputs {
                    resource.set(&name, input).unwrap();
                }
                return resource.into();
            }
            let add = |object: Object, (name, input): (String, Input)| object.with(&name, input);
            return inputs.into_iter().fold(Object::new(), add).into();
        }
        from_str::<String>(json).unwrap_or(json.into()).into()
    }
}

fn walk(json: &str) -> (Resource, Vec<String>) {
    let fields: Fields = from_str(json).unwrap();
    let name: String = from_str(fields.get("resourceType").unwrap().get()).unwrap();
    let mut resource = Resource::new(&name).unwrap();
    let mut walk = Walk::default();
    for (name, input) in walk.fields(&fields, "") {
        resource.set(&name, input).unwrap();
    }
    while let Some((path, json)) = walk.metadata.pop() {
        let input = walk.item(Some(json), None, path.clone());
        resource.set(&path, input).unwrap();
    }
    (resource, walk.paths)
}

#[test]
fn every_file_can_be_built_from_code() {
    let files = valid_files();
    assert!(files.len() > 100);
    for (file, json) in files {
        if !ONLY_NULLS.contains(&file.as_str()) {
            let written = walk(&json).0.to_json();
            assert!(same_json(&json, &written), "{file} became\n{written}");
        }
    }
}

/// What is left must parse. If nothing may be left, nothing must change.
#[test]
fn every_path_can_be_removed_or_says_why_not() {
    let (mut removed, mut refused) = (0, 0);
    for (file, json) in valid_files() {
        let resource = ironfly::parse(&json).unwrap();
        let before = resource.to_json();
        for path in walk(&json).1 {
            let mut resource = resource.clone();
            let result = resource.remove(&path);
            let after = resource.to_json();
            match result {
                Ok(was_there) => {
                    removed += 1;
                    assert!(was_there && after.len() < before.len(), "{file} {path}");
                    assert!(ironfly::parse(&after).is_ok(), "{file} {path}\n{after}");
                }
                Err(errors) => {
                    refused += 1;
                    assert_eq!(errors.len(), 1, "{file} {path}");
                    assert_eq!(after, before, "{file} {path}");
                }
            }
        }
    }
    println!("{removed} removed, {refused} refused");
    assert!(removed > 1000 && refused > 100);
}

/// Tries paths that often don't fit, such as a second kind of value in an extension.
#[test]
fn every_path_can_be_set_or_says_why_not() {
    const PROBES: [&str; 6] = [
        "id",
        "text",
        "value",
        "valueCode",
        "valueQuantity.unit",
        "period.start.id",
    ];
    let (mut set, mut refused) = (0, 0);
    for (file, json) in valid_files() {
        let resource = ironfly::parse(&json).unwrap();
        let before = resource.to_json();
        for path in walk(&json).1 {
            for path in PROBES.map(|probe| format!("{path}.{probe}")) {
                let mut resource = resource.clone();
                let result = resource.set(&path, "1");
                let after = resource.to_json();
                if result.is_ok() {
                    set += 1;
                    assert!(ironfly::parse(&after).is_ok(), "{file} {path}\n{after}");
                } else {
                    refused += 1;
                    assert_eq!(after, before, "{file} {path}");
                }
            }
        }
    }
    println!("{set} set, {refused} refused");
    assert!(set > 1000 && refused > 1000);
}
