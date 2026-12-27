//! Finds the line and column of each issue, as Ironfly's errors only have a path: see `docs/api-requests.md`.

use crate::Issue;
use serde_json::{from_str, value::RawValue};
use std::collections::HashMap;

/// An issue, and what is left of its path. How many steps led to its place so far, and the place.
struct Wanted<'a> {
    steps: Vec<&'a str>,
    depth: usize,
    /// In bytes from the start.
    place: usize,
}

pub fn place(json: &str, issues: &mut [Issue]) {
    let steps = |issue: &'_ Issue| -> Vec<String> {
        // `Patient.name[0].given` as `name`, `0]`, `given`. A url in a path has no brackets.
        let path = issue.path.replace('[', ".").replace(".x]", "[x]");
        path.split('.').skip(1).map(Into::into).collect()
    };
    let paths: Vec<_> = issues.iter().map(steps).collect();
    let mut wanted: Vec<_> = paths
        .iter()
        .map(|path| Wanted {
            steps: path.iter().map(String::as_str).collect(),
            depth: 0,
            place: 0,
        })
        .collect();
    if let Ok(root) = from_str::<&RawValue>(json) {
        find(root, 0, json, &mut wanted.iter_mut().collect::<Vec<_>>());
    }
    let lines = Lines::new(json);
    for (issue, wanted) in issues.iter_mut().zip(wanted) {
        (issue.line, issue.column) = lines.at(json, wanted.place);
        if let Some(at) = in_message(&issue.text).filter(|_| issue.path.is_empty()) {
            (issue.line, issue.column) = at;
        }
    }
}

/// Goes down only where an issue is, and all of them at once, as each level reads the text again.
fn find(value: &RawValue, depth: usize, json: &str, wanted: &mut [&mut Wanted]) {
    let place = value.get().as_ptr() as usize - json.as_ptr() as usize;
    for issue in wanted.iter_mut().filter(|issue| issue.depth <= depth) {
        (issue.depth, issue.place) = (depth, place);
    }
    let mut groups: HashMap<&str, Vec<&mut Wanted>> = HashMap::new();
    for issue in wanted.iter_mut() {
        if let Some(step) = issue.steps.get(depth) {
            groups.entry(step).or_default().push(issue);
        }
    }
    if groups.is_empty() {
        return;
    }
    if let Ok(items) = from_str::<Vec<&RawValue>>(value.get()) {
        for (step, mut group) in groups {
            let index = step.strip_suffix(']').and_then(|i| i.parse::<usize>().ok());
            if let Some(item) = index.and_then(|i| items.get(i)) {
                find(item, depth + 1, json, &mut group);
            }
        }
    } else if let Ok(fields) = from_str::<HashMap<String, &RawValue>>(value.get()) {
        for (step, mut group) in groups {
            // The metadata in `_birthDate` comes last: it has only what `birthDate` hasn't.
            let mut values: Vec<_> = fields
                .iter()
                .filter(|(key, _)| is_named(key, step))
                .collect();
            // Of two choices, the second is the error.
            values.sort_by_key(|(key, value)| (key.starts_with('_'), value.get().as_ptr()));
            for (key, value) in values {
                let mut group: Vec<_> = group.iter_mut().map(|issue| &mut **issue).collect();
                // The value itself is a better place than its metadata.
                if key.starts_with('_') && fields.contains_key(key.trim_start_matches('_')) {
                    group.retain(|issue| issue.steps.len() > depth + 1);
                }
                find(value, depth + 1, json, &mut group);
            }
        }
    }
}

/// `value[x]` is `valueQuantity`, and a primitive's metadata is in `_birthDate`.
fn is_named(key: &str, step: &str) -> bool {
    let name = key.strip_prefix('_').unwrap_or(key);
    if key == step || name == step {
        return true;
    }
    let choice = step.strip_suffix("[x]");
    let Some(rest) = choice.and_then(|choice| name.strip_prefix(choice)) else {
        return false;
    };
    // R4 has elements that only look like a type of the choice beside them, such as `amountType`.
    let is_other = match step {
        "amount[x]" => ["Type", "Text", "RatioLowLimit"].contains(&rest),
        "studyEffective[x]" | "participantEffective[x]" => {
            ["Description", "GroupMeasure", "TimeFromStart"].contains(&rest)
        }
        _ => false,
    };
    !is_other && (rest.is_empty() || rest.starts_with(|c: char| c.is_ascii_uppercase()))
}

/// The end of `expected ident at line 1 column 39`, where the JSON itself is wrong.
fn in_message(text: &str) -> Option<(usize, usize)> {
    let (line, column) = text.rsplit_once(" at line ")?.1.split_once(" column ")?;
    Some((line.parse().ok()?, column.parse().ok()?))
}

/// Where each line starts.
struct Lines(Vec<usize>);

impl Lines {
    fn new(json: &str) -> Lines {
        let ends = json.match_indices('\n').map(|(i, _)| i + 1);
        Lines([0].into_iter().chain(ends).collect())
    }

    fn at(&self, json: &str, place: usize) -> (usize, usize) {
        let line = self.0.partition_point(|start| *start <= place);
        let start = self.0.get(line - 1).copied().unwrap_or_default();
        (
            line,
            json.get(start..place).unwrap_or_default().chars().count() + 1,
        )
    }
}
