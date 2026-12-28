//! Evaluates the paths that `dotnet run tests/fhirpath.cs` asks about, which compares what they find. See `docs/test-stand.md`.
//! It reads questions and writes answers:
//! `{"constants": {"born": ["Date", "1978-03"]}, "files": [{"file": "patient.json", "paths": ["gender", "name.x()"]}]}`
//! `[[["code male"], "5: x isn't supported"]]`

#![allow(clippy::indexing_slicing, clippy::panic, clippy::unwrap_used)]

use ironfly_fhirpath::{Context, Item, Path};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufWriter, Write},
    path::Path as File,
    sync::Mutex,
    thread,
};

#[test]
#[ignore = "needs the questions of tests/fhirpath.cs"]
fn answers_every_question() {
    let folder = File::new(env!("CARGO_MANIFEST_DIR")).join("../target/fhirpath");
    let questions = fs::read_to_string(folder.join("questions.json")).unwrap();
    let questions: Value = serde_json::from_str(&questions).unwrap();
    let files = questions["files"].as_array().unwrap();
    let mut answers = vec![Value::Null; files.len()];
    // Each thread takes the next file. A context can't be shared.
    let work = Mutex::new(files.iter().zip(&mut answers));
    let next = || work.lock().unwrap().next();
    thread::scope(|scope| {
        for _ in 0..thread::available_parallelism().unwrap().get() {
            scope.spawn(|| {
                let context = context(&questions["constants"]);
                while let Some((file, found)) = next() {
                    *found = answer(file, &context);
                }
            });
        }
    });
    let mut file = BufWriter::new(fs::File::create(folder.join("answers.json")).unwrap());
    serde_json::to_writer(&mut file, &answers).unwrap();
    file.flush().unwrap();
}

fn context(constants: &Value) -> Context {
    let mut context = Context::new();
    for (name, value) in constants.as_object().unwrap() {
        let text = value[1].as_str().unwrap().to_string();
        let item = match value[0].as_str().unwrap() {
            "String" => Item::String(text),
            "Date" => Item::Date(text),
            "DateTime" => Item::DateTime(text),
            "Time" => Item::Time(text),
            other => panic!("a constant of type {other}"),
        };
        context.constant(name, item);
    }
    context
}

fn answer(question: &Value, context: &Context) -> Value {
    let file = question["file"].as_str().unwrap();
    let resource = ironfly::parse(&fs::read_to_string(file).unwrap());
    let paths = question["paths"].as_array().unwrap().iter();
    let answers = paths.map(|path| match &resource {
        Ok(resource) => {
            let path = Path::new_with(path.as_str().unwrap(), context);
            match path.and_then(|path| path.evaluate_with(resource, context)) {
                Ok(items) => items.iter().map(show).collect(),
                Err(error) => json!(error.to_string()),
            }
        }
        Err(errors) => json!(format!("{errors:?}")),
    });
    answers.collect()
}

/// `code usual`, or only the type if it has no text.
fn show(item: &Item) -> String {
    let kind = match item {
        Item::Resource(resource) => resource.resource_type(),
        Item::Element(element) => element.type_name(),
        Item::Boolean(_) => "boolean",
        Item::Integer(_) => "integer",
        Item::Decimal(_) => "decimal",
        Item::Date(_) => "date",
        Item::DateTime(_) => "dateTime",
        Item::Time(_) => "time",
        _ => "string",
    };
    let text = item.text().map(|text| format!(" {text}"));
    format!("{kind}{}", text.unwrap_or_default())
}
