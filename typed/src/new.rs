//! New values, which fit only elements of their own type.

use crate::{Boolean, Date, Decimal, Integer, PlainText, Text, TimeOfDay};
use ironfly::{Input, Object, Resource};
use std::marker::PhantomData;

/// A new value for an element, or a new resource: `HumanName::new()` or `Patient::new()`.
///
/// ```
/// use ironfly_typed::{HumanName, Patient};
///
/// let name = HumanName::new().family("Chalmers").given(["Peter", "James"]);
/// let patient = Patient::new().birth_date("1974-12-25").name([name]).build().unwrap();
/// assert_eq!(patient.get("birthDate").unwrap().text().unwrap(), "1974-12-25");
///
/// let errors = Patient::new().birth_date("yesterday").build().unwrap_err();
/// assert_eq!(errors[0].path, "Patient.birthDate");
/// ```
///
/// Only names and types are checked at once, the rest when the resource is built or changed.
#[derive(Clone, Debug)]
pub struct New<T> {
    pub(crate) object: Object,
    class: PhantomData<T>,
}

impl<T> New<T> {
    pub(crate) fn empty() -> Self {
        New {
            object: Object::new(),
            class: PhantomData,
        }
    }

    pub(crate) fn with(self, name: &str, value: impl Into<Input>) -> Self {
        New {
            object: self.object.with(name, value),
            ..self
        }
    }
}

impl<T> From<New<T>> for Input {
    fn from(new: New<T>) -> Input {
        new.object.into()
    }
}

/// A value that fits an element of the class `T`. Its format is checked when it is used, such as that of a date.
#[diagnostic::on_unimplemented(message = "`{Self}` doesn't fit a FHIR `{T}`")]
pub trait ValueOf<T>: Into<Input> {}

impl ValueOf<Text<'_>> for &str {}
impl ValueOf<Text<'_>> for String {}
impl ValueOf<PlainText<'_>> for &str {}
impl ValueOf<PlainText<'_>> for String {}
impl ValueOf<Boolean<'_>> for bool {}
impl ValueOf<Integer<'_>> for i32 {}
impl ValueOf<Decimal<'_>> for &str {}
impl ValueOf<Decimal<'_>> for String {}
impl ValueOf<Decimal<'_>> for i32 {}
impl ValueOf<Date<'_>> for &str {}
impl ValueOf<Date<'_>> for String {}
impl ValueOf<TimeOfDay<'_>> for &str {}
impl ValueOf<TimeOfDay<'_>> for String {}
impl ValueOf<Resource> for Resource {}
/// Its metadata, such as its extensions.
impl<T: Primitive> ValueOf<T> for Object {}

/// The classes of primitives that can have metadata: all but `PlainText`.
pub trait Primitive {}

pub(crate) fn items<T>(values: impl IntoIterator<Item = impl ValueOf<T>>) -> Vec<Input> {
    values.into_iter().map(Into::into).collect()
}
