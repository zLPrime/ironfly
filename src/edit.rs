//! Creates and changes resources, with the checks of the parser.

use crate::{
    Category, Error, Input, Object, Resource,
    input::{self, item, items, url},
    json::MAX_DEPTH,
    meta::{self, Definition, Type},
    model::{Element, Value},
    parser::{self, check_extension, error},
};

impl Resource {
    /// A resource without elements.
    ///
    /// ```
    /// let patient = ironfly::Resource::new("Patient").unwrap();
    /// assert_eq!(patient.to_json(), r#"{"resourceType":"Patient"}"#);
    /// ```
    pub fn new(type_name: &str) -> Result<Resource, Vec<Error>> {
        Resource::from_object(type_name, Object::new())
    }

    /// A resource with these elements, or every error in them.
    ///
    /// ```
    /// use ironfly::{Object, Resource};
    ///
    /// let object = Object::new().with("active", true).with("birthDate", "yesterday");
    /// let errors = Resource::from_object("Patient", object).unwrap_err();
    /// assert_eq!(errors[0].path, "Patient.birthDate");
    /// ```
    pub fn from_object(type_name: &str, object: Object) -> Result<Resource, Vec<Error>> {
        let t = parser::find_resource(type_name, type_name).map_err(|e| vec![e])?;
        let mut errors = Vec::new();
        let elements = input::elements(t, object, type_name, 1, &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(Resource {
            type_name: t.shown_name,
            elements,
        })
    }

    /// Creates an element or replaces it. If there is an error, nothing changes.
    ///
    /// ```
    /// let mut patient = ironfly::Resource::new("Patient").unwrap();
    /// patient.set("birthDate", "1974-12-25").unwrap();
    /// patient.set("name", [ironfly::Object::new().with("given", ["Peter", "James"])]).unwrap();
    /// patient.set("name[0].given[1]", "Jim").unwrap();
    ///
    /// let errors = patient.set("birthDate", "yesterday").unwrap_err();
    /// assert_eq!(errors[0].path, "Patient.birthDate");
    /// assert_eq!(patient.get("birthDate").unwrap().text().unwrap(), "1974-12-25");
    /// ```
    ///
    /// The path is as in errors, without the type. A missing parent is created if it doesn't repeat, such as `meta`.
    ///
    /// Of a primitive, text sets the value and keeps the `id` and extensions. An [`Object`] does the reverse.
    pub fn set(&mut self, path: &str, value: impl Into<Input>) -> Result<(), Vec<Error>> {
        self.change(path, Change::Set(value.into())).map(drop)
    }

    /// Adds an item after those of a repeating element. If there is an error, nothing changes.
    ///
    /// ```
    /// let mut patient = ironfly::Resource::new("Patient").unwrap();
    /// patient.add("name", ironfly::Object::new().with("family", "Chalmers")).unwrap();
    /// patient.add("name[0].given", "Peter").unwrap();
    /// ```
    pub fn add(&mut self, path: &str, value: impl Into<Input>) -> Result<(), Vec<Error>> {
        self.change(path, Change::Add(value.into())).map(drop)
    }

    /// Removes an item, or an element with all its items. Returns whether it was there. If there is an error, nothing changes.
    ///
    /// ```
    /// let mut patient = ironfly::parse(r#"{"resourceType":"Patient","name":[{"text":"Peter"}]}"#).unwrap();
    /// assert!(patient.remove("name[0].text").is_err()); // It would leave an empty name.
    /// assert_eq!(patient.remove("name[0]").unwrap(), true);
    /// assert_eq!(patient.remove("name[0]").unwrap(), false);
    /// ```
    pub fn remove(&mut self, path: &str) -> Result<bool, Vec<Error>> {
        self.change(path, Change::Remove)
    }

    /// Removes a primitive's value, but keeps its `id` and extensions. Without any, it is the same as [`Resource::remove`].
    ///
    /// ```
    /// let json = r#"{"resourceType":"Patient","birthDate":"1974-12-25","_birthDate":{"id":"a"}}"#;
    /// let mut patient = ironfly::parse(json).unwrap();
    /// patient.remove_value("birthDate").unwrap();
    /// assert_eq!(patient.to_json(), r#"{"resourceType":"Patient","_birthDate":{"id":"a"}}"#);
    /// ```
    pub fn remove_value(&mut self, path: &str) -> Result<bool, Vec<Error>> {
        self.change(path, Change::RemoveValue)
    }

    fn change(&mut self, path: &str, change: Change) -> Result<bool, Vec<Error>> {
        let path_so_far = self.type_name.into();
        let parent = Parent::resource(self, path_so_far, 1).map_err(|e| vec![e])?;
        parent.change(path, change)
    }
}

enum Change {
    Set(Input),
    Add(Input),
    Remove,
    RemoveValue,
}

impl Change {
    fn removes(&self) -> bool {
        matches!(self, Change::Remove | Change::RemoveValue)
    }
}

/// A resource or element that a path leads into.
struct Parent<'a> {
    t: &'static Type,
    elements: &'a mut Vec<Element>,
    /// As in errors, such as `Patient.name[0]`.
    path: String,
    /// How many objects and arrays it is inside of, and itself.
    depth: usize,
    /// A resource, or a primitive with a value.
    may_be_empty: bool,
}

impl<'a> Parent<'a> {
    fn resource(resource: &'a mut Resource, path: String, depth: usize) -> Result<Self, Error> {
        Ok(Parent {
            t: parser::find_resource(resource.type_name, &path)?,
            elements: &mut resource.elements,
            path,
            depth,
            may_be_empty: true,
        })
    }

    /// `path` is the rest of it, such as `given[1]`. Returns whether anything changed.
    fn change(self, path: &str, change: Change) -> Result<bool, Vec<Error>> {
        let (step, rest) = match path.split_once('.') {
            Some((step, rest)) => (step, Some(rest)),
            None => (path, None),
        };
        let (name, index) = name_and_index(step);
        let is_choice = name.ends_with("[x]") && self.t.elements.iter().any(|d| d.name == name);
        let is_there = self.elements.iter().any(|e| e.definition.name == name);
        if is_choice && !is_there && change.removes() {
            return Ok(false);
        }
        let definition = self.definition(name).map_err(|e| vec![e])?;
        let path = format!("{}.{}", self.path, definition.name);
        let invalid = |why: &str| Err(vec![error(Category::InvalidPath, &path, why)]);
        match (definition.repeats, index, rest, &change) {
            (false, Some(_), ..) | (false, _, None, Change::Add(_)) => {
                return invalid("doesn't repeat");
            }
            (true, None, Some(_), _) => return invalid("needs an index, such as [0]"),
            (true, Some(_), None, Change::Add(_)) => {
                return invalid("an index, but add has none");
            }
            _ => {}
        }

        let is_named = |e: &Element| e.definition.name == definition.name;
        let start = self.elements.iter().position(is_named);
        let start = start.unwrap_or(self.elements.len());
        let count = self
            .elements
            .iter()
            .skip(start)
            .take_while(|e| is_named(e))
            .count();
        let place = Place {
            definition,
            start,
            count,
            index,
        };
        let is_missing = index.is_some_and(|i| i >= count);
        if is_missing && !change.removes() {
            return invalid(&format!("has only {count} items"));
        }
        match rest {
            Some(rest) => self.enter(place, path, rest, change),
            None => self.replace(place, path, change),
        }
    }

    /// `value[x]` is the choice that is there, if any.
    fn definition(&self, name: &str) -> Result<&'static Definition, Error> {
        let mut choices = self.elements.iter().map(|e| e.definition);
        match choices.find(|d| d.name == name && name.ends_with("[x]")) {
            Some(definition) => Ok(definition),
            None => input::definition(self.t, name, &self.path),
        }
    }

    /// Makes the change here, at the end of the path.
    fn replace(self, place: Place, path: String, change: Change) -> Result<bool, Vec<Error>> {
        let Place {
            definition,
            start,
            count,
            index,
        } = place;
        let end = start + count;
        let range = match (&change, index) {
            (Change::Add(_), _) => end..end,
            (_, Some(i)) if i >= count => return Ok(false), // Only removing gets here.
            (_, Some(i)) => start + i..start + i + 1,
            (_, None) => start..end,
        };
        let old = self.elements.get(range.start).filter(|_| !range.is_empty());
        let is_another_choice = old.is_some_and(|e| e.definition.json_name != definition.json_name);
        let mut errors = Vec::new();
        let new = match change {
            _ if change.removes() && (old.is_none() || is_another_choice) => return Ok(false),
            Change::Remove => Vec::new(),
            Change::RemoveValue => {
                let mut new: Vec<_> = self
                    .elements
                    .get(range.clone())
                    .unwrap_or_default()
                    .to_vec();
                new.retain(|e| matches!(e.metadata, Some(Value::Complex(_))));
                new.iter_mut().for_each(|e| e.value = None);
                new
            }
            Change::Set(input) if index.is_none() => {
                let mut new = items(definition, input, &path, self.depth, &mut errors);
                if let (Some(old), [new], false) = (old, &mut new[..], definition.repeats) {
                    keep_other_half(old, new);
                }
                new
            }
            Change::Set(input) | Change::Add(input) => {
                let path = format!("{path}[{}]", index.unwrap_or(count));
                let mut new = item(definition, input, &path, self.depth + 1, &mut errors);
                if let (Some(old), Some(new)) = (old, &mut new) {
                    keep_other_half(old, new);
                }
                new.into_iter().collect()
            }
        };
        if !errors.is_empty() {
            return Err(errors);
        }
        let new_range = range.start..range.start + new.len();
        let new_end = end - range.len() + new.len();
        let old: Vec<_> = self.elements.splice(range, new).collect();
        if let Err(e) = self.check() {
            self.elements.splice(new_range, old);
            return Err(vec![e]);
        }
        remove_gaps(self.elements.get_mut(start..new_end));
        Ok(true)
    }

    /// Follows the rest of the path into an item, creating it if needed.
    fn enter(
        self,
        place: Place,
        path: String,
        rest: &str,
        change: Change,
    ) -> Result<bool, Vec<Error>> {
        let Place {
            definition,
            start,
            count,
            index,
        } = place;
        let depth = self.depth + 1 + usize::from(definition.repeats);
        if depth > MAX_DEPTH {
            let message = format!("nesting over {MAX_DEPTH} levels");
            return Err(vec![error(Category::TooLarge, &path, &message)]);
        }
        let item_path = index.map_or(path.clone(), |i| format!("{path}[{i}]"));
        let t = meta::find(definition.type_name);
        // A primitive's elements are its metadata.
        let is_primitive = t.is_none();
        if is_primitive && definition.metadata_name.is_none() {
            let name = rest.split('.').next().unwrap_or_default();
            return Err(vec![parser::not_found(None, name, &item_path)]);
        }
        let Some(t) = t.or_else(|| meta::find("Element")) else {
            return Ok(false); // Never happens: it is always there.
        };

        let items = self.elements.get_mut(start..start + count);
        let item = items.and_then(|items| items.get_mut(index.unwrap_or_default()));
        let is_another_choice = item
            .as_ref()
            .is_some_and(|e| e.definition.json_name != definition.json_name);
        if is_another_choice && !change.removes() {
            return Err(vec![error(
                Category::MultipleChoices,
                &path,
                "has another type",
            )]);
        }
        let mut new = Vec::new();
        let Some(item) = item.filter(|_| !is_another_choice) else {
            if t.is_resource {
                return match change {
                    _ if change.removes() => Ok(false),
                    _ => {
                        let message = "no resource";
                        Err(vec![error(Category::InvalidPath, &item_path, message)])
                    }
                };
            }
            let parent = Parent {
                t,
                elements: &mut new,
                path: item_path,
                depth,
                may_be_empty: false,
            };
            if !parent.change(rest, change)? {
                return Ok(false); // Nothing to remove, but the rest of the path is checked.
            }
            let new = Some(Value::Complex(new));
            let (type_name, value, metadata) = match is_primitive {
                true => (definition.type_name, None, new),
                false => (t.shown_name, new, None),
            };
            self.elements.push(Element {
                definition,
                type_name,
                value,
                metadata,
            });
            if let Err(e) = self.check() {
                self.elements.pop();
                return Err(vec![e]);
            }
            return Ok(true);
        };
        if let Some(Value::Resource(resource)) = &mut item.value {
            let parent = Parent::resource(resource, item_path, depth).map_err(|e| vec![e])?;
            return parent.change(rest, change);
        }
        let may_be_empty = matches!(item.value, Some(Value::Primitive(_)));
        let half = match is_primitive {
            true => &mut item.metadata,
            false => &mut item.value,
        };
        let elements = match half {
            Some(Value::Complex(elements)) => elements,
            _ => &mut new,
        };
        let parent = Parent {
            t,
            elements,
            path: item_path,
            depth,
            may_be_empty,
        };
        let is_changed = parent.change(rest, change)?;
        if !new.is_empty() {
            *half = Some(Value::Complex(new));
        }
        if matches!(half, Some(Value::Complex(elements)) if elements.is_empty()) {
            *half = None;
        }
        if is_changed {
            remove_gaps(self.elements.get_mut(start..start + count));
        }
        Ok(is_changed)
    }

    /// The rules that depend on several of its elements.
    fn check(&self) -> Result<(), Error> {
        if self.elements.is_empty() && !self.may_be_empty {
            let message = "must have a value or children (ele-1)";
            return Err(error(Category::EmptyElement, &self.path, message));
        }
        if self.t.shown_name == "Extension" {
            let names: Vec<_> = self.elements.iter().map(|e| e.definition.name).collect();
            check_extension(&names, url(self.elements).as_deref(), &self.path)?;
        }
        Ok(())
    }
}

/// Where a step of the path leads: `count` items from `start` in the parent, or one of them.
struct Place {
    definition: &'static Definition,
    start: usize,
    count: usize,
    index: Option<usize>,
}

/// `given[1]` is `given` and 1, but `value[x]` is only a name.
fn name_and_index(step: &str) -> (&str, Option<usize>) {
    let parts = step.strip_suffix(']').and_then(|s| s.rsplit_once('['));
    let parts = parts.filter(|(_, index)| index.bytes().all(|b| b.is_ascii_digit()));
    match parts.map(|(name, index)| (name, index.parse())) {
        Some((name, Ok(index))) => (name, Some(index)),
        _ => (step, None),
    }
}

/// A primitive's metadata if only its value is new, or the reverse. Not for a choice of another type.
fn keep_other_half(old: &Element, new: &mut Element) {
    if old.definition.json_name == new.definition.json_name {
        new.value = new.value.take().or_else(|| old.value.clone());
        new.metadata = new.metadata.take().or_else(|| old.metadata.clone());
    }
}

/// Once no item has metadata, `_given` isn't needed, nor `given` once none has a value.
fn remove_gaps(items: Option<&mut [Element]>) {
    let items = items.unwrap_or_default();
    let is_gap = |half: &Option<Value>| matches!(half, None | Some(Value::Null));
    if items.iter().all(|e| is_gap(&e.value)) {
        items.iter_mut().for_each(|e| e.value = None);
    }
    if items.iter().all(|e| is_gap(&e.metadata)) {
        items.iter_mut().for_each(|e| e.metadata = None);
    }
}
