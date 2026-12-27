//! Runs the paths of SQL on FHIR's tests, which `dotnet run tests/sql-on-fhir.cs` downloads. See `docs/test-stand.md`.
//! They expect the rows of a view, so this has just enough of one. The table maker of stage 22 replaces it.

#![allow(clippy::indexing_slicing, clippy::unwrap_used)]

use ironfly_fhirpath::{Context, Item, Path};
use serde_json::{Map, Value};
use std::{collections::BTreeMap, fs, path::Path as File};

type Row = BTreeMap<String, Value>;

/// They need numbers, dates or boundaries, so each must still be an error.
const LATER: [&str; 18] = [
    "constant_types: date",
    "constant_types: dateTime",
    "constant_types: decimal",
    "constant_types: instant",
    "constant_types: positiveInt",
    "constant_types: time",
    "constant_types: unsignedInt",
    "fhirpath_numbers: add observation",
    "fn_boundary: decimal lowBoundary",
    "fn_boundary: decimal highBoundary",
    "fn_boundary: datetime lowBoundary",
    "fn_boundary: datetime highBoundary",
    "fn_boundary: date lowBoundary",
    "fn_boundary: date highBoundary",
    "fn_boundary: time lowBoundary",
    "fn_boundary: time highBoundary",
    "where: where path with greater than inequality",
    "where: where path with less than inequality",
];

/// Errors of the view, not of its paths.
const VIEWS: [&str; 5] = [
    "union: column mismatch",
    "union: column order mismatch",
    "validate: empty",
    "validate: missing resource",
    "view_resource: resource not specified",
];

#[test]
#[ignore = "needs the downloaded tests"]
fn every_path_gives_its_values() {
    let folder = File::new(env!("CARGO_MANIFEST_DIR")).join("../target/sql-on-fhir/tests");
    let mut files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect();
    files.sort();
    let (mut passed, mut later, mut views, mut failed) = (0, 0, 0, 0);
    for path in files {
        let file: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        for test in list(&file["tests"]) {
            let name = path.file_stem().unwrap().to_str().unwrap();
            let name = format!("{name}: {}", test["title"].as_str().unwrap());
            if VIEWS.contains(&name.as_str()) {
                views += 1;
                continue;
            }
            let found = view(&test["view"], list(&file["resources"]));
            let wanted: Vec<Row> = list(&test["expect"]).iter().map(row).collect();
            let passes = match &found {
                Err(_) if LATER.contains(&name.as_str()) => {
                    later += 1;
                    continue;
                }
                _ if LATER.contains(&name.as_str()) => false,
                Ok(rows) => test.get("expect").is_some() && sorted(rows) == sorted(&wanted),
                Err(why) => {
                    println!("error {name}: {why}");
                    test["expectError"] == true
                }
            };
            match passes {
                true => passed += 1,
                false => {
                    failed += 1;
                    println!("FAIL  {name}\n  expected {wanted:?}\n  found    {found:?}");
                }
            }
        }
    }
    println!("{passed} passed, {later} for later stages, {failed} failed");
    assert_eq!(failed, 0);
    // Otherwise a renamed test would be left out unnoticed.
    assert_eq!((later, views), (LATER.len(), VIEWS.len()));
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn row(value: &Value) -> Row {
    value.as_object().unwrap().clone().into_iter().collect()
}

/// The order of the rows isn't part of the result.
fn sorted(rows: &[Row]) -> Vec<String> {
    let mut rows: Vec<_> = rows.iter().map(|row| format!("{row:?}")).collect();
    rows.sort();
    rows
}

fn view(view: &Value, resources: &[Value]) -> Result<Vec<Row>, String> {
    let mut context = keys();
    for constant in list(&view["constant"]) {
        let fields = constant.as_object().unwrap();
        let value = fields.iter().find(|(key, _)| key.starts_with("value"));
        let name = constant["name"].as_str().unwrap();
        match value.ok_or("a constant without a value")? {
            (key, _) if key.contains("Date") || key.contains("Time") || key == "valueInstant" => {
                return Err(format!("{key} is for stage 26"));
            }
            (_, Value::String(text)) => context.constant(name, text.as_str()),
            (_, Value::Bool(value)) => context.constant(name, *value),
            (key, value) => {
                let value = value.as_i64().ok_or(format!("{key} is for stage 26"))?;
                context.constant(name, i32::try_from(value).unwrap());
            }
        }
    }
    let mut rows = Vec::new();
    for resource in resources
        .iter()
        .filter(|r| r["resourceType"] == view["resource"])
    {
        let resource = ironfly::parse(&resource.to_string()).unwrap();
        let on = Item::from(&resource);
        let mut is_wanted = true;
        for path in list(&view["where"]) {
            is_wanted &= match find(&path["path"], &on, &context)?.as_slice() {
                [] => false,
                [item] => item.as_bool().ok_or("not a boolean")?,
                _ => return Err("several items in where".into()),
            };
        }
        if is_wanted {
            rows.extend(cross(list(&view["select"]), &on, 0, &mut context)?);
        }
    }
    Ok(rows)
}

fn find<'a>(path: &Value, on: &Item<'a>, context: &Context) -> Result<Vec<Item<'a>>, String> {
    let text = path.as_str().ok_or("a path that isn't text")?;
    let path = Path::new_with(text, context).map_err(|e| format!("{text}: {e}"))?;
    let found = path.evaluate_with(on.clone(), context);
    found.map_err(|e| format!("{text}: {e}"))
}

/// Each row of the first select with each of the second, and so on.
fn cross(
    selects: &[Value],
    on: &Item,
    index: i32,
    context: &mut Context,
) -> Result<Vec<Row>, String> {
    let mut rows = vec![Row::new()];
    for select in selects {
        let others = select_rows(select, on, index, context)?;
        rows = rows
            .iter()
            .flat_map(|row| {
                let both = |other: &Row| row.clone().into_iter().chain(other.clone()).collect();
                others.iter().map(both).collect::<Vec<Row>>()
            })
            .collect();
    }
    Ok(rows)
}

fn select_rows(
    select: &Value,
    on: &Item,
    index: i32,
    context: &mut Context,
) -> Result<Vec<Row>, String> {
    let or_null = select.get("forEachOrNull");
    let mut items = Vec::new();
    if select.get("repeat").is_some() {
        repeat(list(&select["repeat"]), on, context, &mut items)?;
    } else if let Some(path) = select.get("forEach").or(or_null) {
        items = find(path, on, context)?;
        if items.is_empty() && or_null.is_some() {
            return Ok(vec![nulls(select)]);
        }
    } else {
        return item_rows(select, on, index, context);
    }
    let mut rows = Vec::new();
    for (index, item) in items.iter().enumerate() {
        rows.extend(item_rows(
            select,
            item,
            i32::try_from(index).unwrap(),
            context,
        )?);
    }
    Ok(rows)
}

fn item_rows(
    select: &Value,
    on: &Item,
    index: i32,
    context: &mut Context,
) -> Result<Vec<Row>, String> {
    context.constant("rowIndex", index);
    let mut columns = Row::new();
    for column in list(&select["column"]) {
        let mut values: Vec<_> = find(&column["path"], on, context)?
            .iter()
            .map(json)
            .collect();
        let value = match values.len() {
            _ if column["collection"] == true => values.into(),
            0 | 1 => values.pop().unwrap_or_default(),
            _ => return Err(format!("several items in {}", column["path"])),
        };
        columns.insert(column["name"].as_str().unwrap().into(), value);
    }
    let mut rows = cross(list(&select["select"]), on, index, context)?;
    if let Some(union) = select.get("unionAll") {
        let mut all = Vec::new();
        for part in list(union) {
            all.extend(select_rows(part, on, index, context)?);
        }
        let both = |row: &Row| {
            let joined = all.iter().map(|other| {
                let mut row = row.clone();
                row.extend(other.clone());
                row
            });
            joined.collect::<Vec<_>>()
        };
        rows = rows.iter().flat_map(both).collect();
    }
    rows.iter_mut().for_each(|row| row.extend(columns.clone()));
    Ok(rows)
}

fn repeat<'a>(
    paths: &[Value],
    on: &Item<'a>,
    context: &Context,
    items: &mut Vec<Item<'a>>,
) -> Result<(), String> {
    for path in paths {
        for item in find(path, on, context)? {
            items.push(item.clone());
            repeat(paths, &item, context, items)?;
        }
    }
    Ok(())
}

/// The row of a `forEachOrNull` that found nothing.
fn nulls(select: &Value) -> Row {
    let columns = list(&select["column"]).iter().map(|column| {
        let value = match column["path"] == "%rowIndex" {
            true => 0.into(),
            false => Value::Null,
        };
        (column["name"].as_str().unwrap().into(), value)
    });
    let inside = list(&select["select"])
        .iter()
        .chain(list(&select["unionAll"]).first());
    columns.chain(inside.flat_map(nulls)).collect()
}

fn json(item: &Item) -> Value {
    let text = item.text().unwrap_or_default();
    let is_text = match item {
        Item::Element(e) => ![
            "boolean",
            "decimal",
            "integer",
            "positiveInt",
            "unsignedInt",
        ]
        .contains(&e.type_name()),
        Item::String(_) => true,
        _ => false,
    };
    match is_text {
        true => Value::String(text.into()),
        false => serde_json::from_str(&text).unwrap_or(Value::Object(Map::new())),
    }
}

/// With the id as the key: <https://sql-on-fhir.org/ig/latest/StructureDefinition-ViewDefinition.html>.
fn keys() -> Context {
    let mut context = Context::new();
    context.constant("rowIndex", 0);
    context.function("getResourceKey", 0..=0, |input, _| match input {
        [Item::Resource(resource)] => Ok(resource.get("id").map(Item::from).into_iter().collect()),
        _ => Err("only a resource has a key".into()),
    });
    context.function("getReferenceKey", 0..=1, |input, arguments| {
        let mut keys = Vec::new();
        for item in input {
            let found = Path::new("reference").unwrap().evaluate(item.clone());
            for reference in found.map_err(|error| error.message)? {
                let text = reference.text().unwrap_or_default();
                if let Some((name, id)) = text.split_once('/')
                    && arguments.first().is_none_or(|wanted| *wanted == name)
                {
                    keys.push(id.into());
                }
            }
        }
        Ok(keys)
    });
    context
}
