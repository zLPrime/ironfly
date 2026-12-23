//! Changes a resource with `Resource::set`, `add` and `remove`, at paths the compiler checks.

use crate::{Extension, Primitive, ValueOf, new::items};
use ironfly::{Element, Error, Resource};
use std::marker::PhantomData;

/// An element to change, which may not exist yet, or a resource: `Patient::edit(&mut resource)`.
///
/// ```
/// use ironfly_typed::{HumanName, Patient};
///
/// let name = HumanName::new().given(["Peter", "James"]);
/// let mut resource = Patient::new().name([name]).build().unwrap();
/// let mut patient = Patient::edit(&mut resource).unwrap(); // `None` if it is another type.
/// patient.name().at(0).given().at(1).set("Jim").unwrap();
/// patient.name().add(HumanName::new().text("Pete")).unwrap();
/// patient.meta().last_updated().set("2026-12-22T09:30:10Z").unwrap(); // Creates `meta`.
/// assert!(patient.birth_date().set("yesterday").is_err()); // Nothing changed.
/// assert!(resource.to_json().contains(r#""name":[{"given":["Peter","Jim"]},{"text":"Pete"}]"#));
/// ```
///
/// To keep one deeper inside, keep the one around it too:
///
/// ```
/// # use ironfly_typed::{HumanName, Patient};
/// # let new = Patient::new().name([HumanName::new().text("Peter")]);
/// # let mut resource = new.build().unwrap();
/// # let mut patient = Patient::edit(&mut resource).unwrap();
/// let mut name = patient.name().at(0);
/// let mut period = name.period();
/// period.start().set("2020").unwrap();
/// period.end().set("2025").unwrap();
/// ```
#[derive(Debug)]
pub struct Edit<'a, T> {
    root: &'a mut Resource,
    /// Such as `name` and 0, then `family`.
    steps: Vec<(&'static str, Option<usize>)>,
    class: PhantomData<T>,
}

impl<'a> From<&'a mut Resource> for Edit<'a, Resource> {
    fn from(root: &'a mut Resource) -> Self {
        Edit {
            root,
            steps: Vec::new(),
            class: PhantomData,
        }
    }
}

impl<'a> Edit<'a, Resource> {
    /// `None` if there is no resource, or one of another type.
    pub(crate) fn of_type<T>(self, type_name: &str) -> Option<Edit<'a, T>> {
        let mut resource = &*self.root;
        let mut element: Option<&Element> = None; // Inside of `resource`.
        for &(name, index) in &self.steps {
            let index = index.unwrap_or_default();
            let next = match element {
                Some(element) => element.all(name).nth(index)?,
                None => resource.all(name).nth(index)?,
            };
            element = Some(next);
            if let Some(nested) = next.resource() {
                (resource, element) = (nested, None);
            }
        }
        (resource.resource_type() == type_name).then_some(Edit {
            root: self.root,
            steps: self.steps,
            class: PhantomData,
        })
    }
}

impl<'a, T> Edit<'a, T> {
    pub(crate) fn child<P>(parent: &'a mut Edit<'_, P>, name: &'static str) -> Self {
        let mut steps = parent.steps.clone();
        steps.push((name, None));
        Edit {
            root: parent.root,
            steps,
            class: PhantomData,
        }
    }

    /// Creates or replaces it, like [`Resource::set`]. If there is an error, nothing changes.
    pub fn set(self, value: impl ValueOf<T>) -> Result<(), Vec<Error>> {
        self.root.set(&path(&self.steps), value)
    }

    /// Removes it. Returns whether it was there. If there is an error, nothing changes.
    pub fn remove(self) -> Result<bool, Vec<Error>> {
        self.root.remove(&path(&self.steps))
    }
}

impl<T: Primitive> Edit<'_, T> {
    /// Its extensions, such as those in `_birthDate`.
    pub fn extension(&mut self) -> Many<'_, Extension<'static>> {
        Many::child(self, "extension")
    }
}

/// A repeating element to change, such as every `name` of a Patient.
#[derive(Debug)]
pub struct Many<'a, T>(Edit<'a, T>);

impl<'a, T> Many<'a, T> {
    pub(crate) fn child<P>(parent: &'a mut Edit<'_, P>, name: &'static str) -> Self {
        Many(Edit::child(parent, name))
    }

    /// One item, counted from 0. If it isn't there, only removing it is no error.
    pub fn at(mut self, index: usize) -> Edit<'a, T> {
        if let Some((_, last)) = self.0.steps.last_mut() {
            *last = Some(index);
        }
        self.0
    }

    /// Adds an item after the others. If there is an error, nothing changes.
    #[allow(clippy::should_implement_trait)] // Named like `Resource::add`.
    pub fn add(self, value: impl ValueOf<T>) -> Result<(), Vec<Error>> {
        self.0.root.add(&path(&self.0.steps), value)
    }

    /// Replaces every item. If there is an error, nothing changes.
    pub fn set(self, values: impl IntoIterator<Item = impl ValueOf<T>>) -> Result<(), Vec<Error>> {
        self.0.root.set(&path(&self.0.steps), items(values))
    }

    /// Removes every item. Returns whether there were any. If there is an error, nothing changes.
    pub fn remove(self) -> Result<bool, Vec<Error>> {
        self.0.remove()
    }
}

/// Such as `name[0].family`.
fn path(steps: &[(&str, Option<usize>)]) -> String {
    let steps = steps.iter().map(|(name, index)| match index {
        Some(index) => format!("{name}[{index}]"),
        None => (*name).into(),
    });
    steps.collect::<Vec<_>>().join(".")
}
