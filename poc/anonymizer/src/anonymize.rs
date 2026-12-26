//! Applies the rules to a resource: finds the elements each one matches, then changes or removes them.

use crate::{
    date::{self, Date},
    lines,
    methods::{Done, substitute},
    path::{Step, around, find, is_in},
    rules::{Method, Rules},
    walk::walk,
};
use ironfly::{Element, Error, Input, Object, Resource};
use std::collections::{BTreeSet, HashMap, HashSet};

/// A rule, or what is left of it in a nested resource that its path leads to.
#[derive(Clone, Copy)]
struct Task<'a> {
    method: &'a Method,
    steps: &'a [Step],
    /// How deep the resource is where the path starts. Only that one and those around it are labelled.
    depth: usize,
}

impl Rules {
    /// The resource without what the rules remove, or what is wrong.
    /// `today` is the number of days since 1970-01-01. It tells who is over 89.
    pub fn anonymize(&self, json: &str, today: i64) -> Result<String, String> {
        let mut resource = ironfly::parse(json).map_err(lines)?;
        let today = date::add((1970, 1, 1), today);
        let done = match self.apply(&mut resource, Vec::new(), 0, None, today) {
            Err(_) if self.skips_errors => {
                resource = Resource::new(resource.resource_type()).map_err(lines)?;
                BTreeSet::from([(Done::Redacted, 0)])
            }
            result => result?,
        };
        label(&mut resource, &done, 0)?;
        Ok(resource.to_json())
    }

    /// Applies the tasks from the resources around it, then every rule, to one resource. Then goes on with those inside it.
    /// Returns what was done, with the depth of each task.
    fn apply<'a>(
        &'a self,
        resource: &mut Resource,
        mut tasks: Vec<Task<'a>>,
        depth: usize,
        // How far dates move, the same in the whole file. `None` until a rule needs it.
        mut days: Option<i64>,
        today: Date,
    ) -> Result<BTreeSet<(Done, usize)>, String> {
        let mut done = BTreeSet::new();
        // Paths, such as `name[0]`. The first rule that matches an element decides, also for everything inside it.
        let mut decided = HashSet::new();
        // Removed after all rules, as `name[1]` would become `name[0]`.
        let mut redacted = HashSet::new();
        // For each nested resource, by its path.
        let mut inner_tasks: HashMap<String, Vec<Task>> = HashMap::new();
        // An earlier rule can have changed the id.
        let own_days = |resource: &Resource, redacted: &HashSet<String>| {
            let id = id(resource).filter(|_| !redacted.contains("id"));
            date::shift_days(&id.unwrap_or_default(), &self.date_shift_key)
        };

        let rules = self.rules.iter();
        let rules = rules.filter(|rule| rule.path.is_for(resource.resource_type()));
        tasks.extend(rules.map(|rule| Task {
            method: &rule.method,
            steps: &rule.path.steps,
            depth,
        }));
        for task in tasks {
            let now = days.unwrap_or_else(|| own_days(resource, &redacted));
            let elements = walk(resource);
            let (found, nested) = find(task.steps, &elements, &redacted);
            // A later rule can change the id, but not the days.
            if matches!(task.method, Method::DateShift) && !(found.is_empty() && nested.is_empty())
            {
                days = Some(now);
            }
            for (path, steps) in nested {
                let inner = Task { steps, ..task };
                inner_tasks.entry(path).or_default().push(inner);
            }
            if found.is_empty() {
                continue;
            }
            let mut changes = Vec::new();
            if let Method::Substitute(new) = task.method {
                changes = substitute(new, &elements, &found, &decided, &redacted)?;
            } else {
                for (path, element) in &elements {
                    if is_in(&found, path)
                        && !is_in(&decided, path)
                        && let Some((new, what)) =
                            self.change(task.method, path, element, &elements, now, today)?
                    {
                        changes.push((path.clone(), new.map(Input::from), what));
                    }
                }
            }
            for (path, new, what) in changes {
                match new {
                    Some(new) => set(resource, &path, new).map_err(lines)?,
                    None => drop(redacted.insert(path)),
                }
                done.insert((what, task.depth));
            }
            decided.extend(found);
        }

        let days = days.unwrap_or_else(|| own_days(resource, &redacted));
        let elements = walk(resource).into_iter();
        let nested = elements.filter_map(|(path, e)| Some((path, e.resource()?.clone())));
        for (path, mut inner) in nested.collect::<Vec<_>>() {
            let tasks = inner_tasks.remove(&path).unwrap_or_default();
            let inner_done = self.apply(&mut inner, tasks, depth + 1, Some(days), today)?;
            // A contained resource can't have a `meta.security`: https://hl7.org/fhir/R4/domainresource.html#invs
            if !path.starts_with("contained[") {
                label(&mut inner, &inner_done, depth + 1)?;
            }
            resource.set(&path, inner).map_err(lines)?;
            done.extend(inner_done);
        }
        remove(resource, &redacted)?;
        Ok(done)
    }
}

fn id(resource: &Resource) -> Option<String> {
    Some(resource.get("id")?.text()?.into_owned())
}

/// Sets a value. If a list is too short, because `replaceWith` has fewer items than an earlier rule kept, adds it.
fn set(resource: &mut Resource, path: &str, new: Input) -> Result<(), Vec<Error>> {
    let list = path.strip_suffix(']').and_then(|p| p.rsplit_once('['));
    match (resource.set(path, new.clone()), list) {
        (Err(errors), Some((list, _))) => resource.add(list, new).map_err(|_| errors),
        (result, _) => result,
    }
}

/// Removes these values, from the last to the first, so that the indexes in the other paths stay right.
fn remove(resource: &mut Resource, paths: &HashSet<String>) -> Result<(), String> {
    let elements = walk(resource);
    // `Resource::remove` takes the metadata of a primitive too: see "API requests" in `docs/plan.md`.
    for (path, element) in &elements {
        let removed = around(path).skip(1).find(|p| paths.contains(*p));
        if let Some(removed) = removed.filter(|_| element.text().is_some() && !paths.contains(path))
        {
            return Err(format!("can't remove {removed} and keep {path}"));
        }
    }
    let elements = elements.into_iter().rev();
    let paths: Vec<_> = elements
        .map(|(path, _)| path)
        .filter(|p| paths.contains(p))
        .collect();
    let mut last = "nothing";
    for path in &paths {
        if around(path).any(|p| p == last) {
            continue; // It went with what is around it.
        }
        last = path;
        let mut result = resource.remove(path);
        // R4 allows no empty element, nor an extension without its url or value. Then what is around it goes too.
        while let (Err(_), Some((outer, _))) = (&result, last.rsplit_once('.')) {
            last = outer;
            result = resource.remove(outer);
        }
        result.map_err(lines)?;
    }
    Ok(())
}

/// Adds what was done to `meta.security`, except by the rules of the resources around it.
fn label(
    resource: &mut Resource,
    done: &BTreeSet<(Done, usize)>,
    depth: usize,
) -> Result<(), String> {
    for (what, _) in done.iter().filter(|(_, d)| *d >= depth) {
        let (code, display) = match what {
            Done::Redacted => ("REDACTED", "redacted"),
            Done::Abstracted => ("ABSTRED", "abstracted"),
            Done::Hashed => ("CRYTOHASH", "cryptographic hash function"),
            Done::Perturbed => (
                "PERTURBED",
                "exact value is replaced with another exact value",
            ),
            Done::Substituted => (
                "SUBSTITUTED",
                "exact value is replaced with a predefined value",
            ),
            Done::Generalized => (
                "GENERALIZED",
                "exact value is replaced with a general value",
            ),
        };
        let is_same = |c: &Element| c.get("code").and_then(Element::text).as_deref() == Some(code);
        let meta = resource.get("meta");
        if meta.is_some_and(|meta| meta.all("security").any(is_same)) {
            continue;
        }
        let mut coding = Object::new().with("code", code).with("display", display);
        // The others aren't in it: https://hl7.org/fhir/R4/v3/ObservationValue/cs.html
        if *what < Done::Perturbed {
            coding = coding.with(
                "system",
                "http://terminology.hl7.org/CodeSystem/v3-ObservationValue",
            );
        }
        resource.add("meta.security", coding).map_err(lines)?;
    }
    Ok(())
}
