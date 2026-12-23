//! A class for each R4 type, over the generic tree of [`ironfly`]. The compiler checks names and types.
//!
//! ```
//! use ironfly_typed::{Observation, ObservationValue};
//!
//! let json = r#"{"resourceType":"Observation","status":"final","valueQuantity":{"value":75.50,"unit":"kg"}}"#;
//! let resource = ironfly::parse(json).unwrap();
//! let observation = Observation::read(&resource).unwrap(); // `None` if it is another type.
//! assert_eq!(observation.status().unwrap().text().unwrap(), "final");
//! let Some(ObservationValue::Quantity(quantity)) = observation.value() else {
//!     panic!("not a Quantity");
//! };
//! assert_eq!(quantity.value().unwrap().text().unwrap(), "75.50");
//! ```
//!
//! [`New`] creates a value or a resource, and [`Edit`] changes one.
//!
//! A class holds no data, only a reference to a [`Resource`](ironfly::Resource) or [`Element`](ironfly::Element),
//! which `generic` gives. So both ways work on the same resource.

mod edit;
mod new;
mod primitive;

pub use classes::*;
pub use edit::{Edit, Many};
pub use new::{New, Primitive, ValueOf};
pub use primitive::{Boolean, Date, Decimal, Integer, PlainText, Text, TimeOfDay};

/// Written by `build.rs`.
#[allow(clippy::should_implement_trait)] // R4 has elements named `add` and `div`.
mod classes {
    use crate::{
        Boolean, Date, Decimal, Edit, Integer, Many, New, PlainText, Text, TimeOfDay, ValueOf,
        new::items,
    };
    use ironfly::{Element, Error, Resource};

    include!(concat!(env!("OUT_DIR"), "/classes.rs"));
}

#[doc = include_str!("../../README.md")]
#[cfg(doctest)]
struct Readme;

/// Mistakes that don't compile.
///
/// This does, so each of the others fails only for its last line:
/// ```
/// use ironfly_typed::*;
/// let resource = ironfly::Resource::new("Patient").unwrap();
/// let patient = Patient::read(&resource).unwrap();
/// let _ = patient.birth_date();
/// ```
/// An unknown element:
/// ```compile_fail,E0599
/// use ironfly_typed::*;
/// let resource = ironfly::Resource::new("Patient").unwrap();
/// let patient = Patient::read(&resource).unwrap();
/// let _ = patient.birth_dat();
/// ```
/// A primitive read as another type:
/// ```compile_fail,E0599
/// use ironfly_typed::*;
/// let resource = ironfly::Resource::new("Patient").unwrap();
/// let patient = Patient::read(&resource).unwrap();
/// let _ = patient.birth_date().unwrap().as_bool();
/// ```
/// ```compile_fail,E0308
/// use ironfly_typed::*;
/// let resource = ironfly::Resource::new("Patient").unwrap();
/// let patient = Patient::read(&resource).unwrap();
/// let _: Option<i32> = patient.active().unwrap().value();
/// ```
/// Text has no other value, and that of a decimal isn't exact:
/// ```compile_fail,E0599
/// use ironfly_typed::*;
/// let resource = ironfly::Resource::new("Patient").unwrap();
/// let patient = Patient::read(&resource).unwrap();
/// let _ = patient.gender().unwrap().value();
/// ```
/// ```compile_fail,E0599
/// use ironfly_typed::*;
/// let _ = |decimal: Decimal| decimal.value();
/// ```
/// A type that a choice can't have:
/// ```compile_fail,E0599
/// use ironfly_typed::*;
/// let _ = |text: Text<'static>| PatientDeceased::String(text);
/// ```
/// An abstract type:
/// ```compile_fail,E0425
/// use ironfly_typed::*;
/// let _ = |resource: DomainResource| ();
/// ```
/// A nested type, whose elements don't tell their type:
/// ```compile_fail,E0599
/// use ironfly_typed::*;
/// let _ = |element: &'static ironfly::Element| PatientContact::read(element);
/// ```
/// New values compile if they fit:
/// ```
/// use ironfly_typed::*;
/// let _ = Patient::new().name([HumanName::new()]).build();
/// let _ = Quantity::new().value("75.50").unit("kg");
/// ```
/// Another type:
/// ```compile_fail,E0277
/// use ironfly_typed::*;
/// let _ = Patient::new().name([Address::new()]);
/// ```
/// ```compile_fail,E0277
/// use ironfly_typed::*;
/// let _ = Patient::new().birth_date(1974);
/// ```
/// ```compile_fail,E0277
/// use ironfly_typed::*;
/// let _ = Patient::new().active("true");
/// ```
/// An `f64`, which would turn `75.50` into `75.5`:
/// ```compile_fail,E0277
/// use ironfly_typed::*;
/// let _ = Quantity::new().value(75.50);
/// ```
/// One value for a repeating element:
/// ```compile_fail,E0277
/// use ironfly_typed::*;
/// let _ = Patient::new().name(HumanName::new());
/// ```
/// Only a resource can be built:
/// ```compile_fail,E0599
/// use ironfly_typed::*;
/// let _ = HumanName::new().build();
/// ```
/// Edits compile if they fit:
/// ```
/// use ironfly_typed::*;
/// let mut resource = Patient::new().build().unwrap();
/// let mut patient = Patient::edit(&mut resource).unwrap();
/// let _ = patient.active().set(true);
/// let _ = patient.name().add(HumanName::new().text("Peter"));
/// ```
/// Another type:
/// ```compile_fail,E0277
/// use ironfly_typed::*;
/// let mut resource = Patient::new().build().unwrap();
/// let mut patient = Patient::edit(&mut resource).unwrap();
/// let _ = patient.active().set("yes");
/// ```
/// ```compile_fail,E0277
/// use ironfly_typed::*;
/// let mut resource = Patient::new().build().unwrap();
/// let mut patient = Patient::edit(&mut resource).unwrap();
/// let _ = patient.name().add(Address::new().text("Peter"));
/// ```
/// Metadata where R4 has none:
/// ```compile_fail,E0599
/// use ironfly_typed::*;
/// let mut resource = Patient::new().build().unwrap();
/// let mut patient = Patient::edit(&mut resource).unwrap();
/// let _ = patient.id().extension();
/// ```
/// ```compile_fail,E0277
/// use ironfly_typed::*;
/// let mut resource = Patient::new().build().unwrap();
/// let mut patient = Patient::edit(&mut resource).unwrap();
/// let _ = patient.id().set(ironfly::Object::new().with("id", "a"));
/// ```
/// An element that doesn't repeat:
/// ```compile_fail,E0599
/// use ironfly_typed::*;
/// let mut resource = Patient::new().build().unwrap();
/// let mut patient = Patient::edit(&mut resource).unwrap();
/// let _ = patient.birth_date().add("1974");
/// ```
/// A repeating element without an index:
/// ```compile_fail,E0599
/// use ironfly_typed::*;
/// let mut resource = Patient::new().build().unwrap();
/// let mut patient = Patient::edit(&mut resource).unwrap();
/// let _ = patient.name().text();
/// ```
/// A resource, which has no value of its own to set:
/// ```compile_fail,E0277
/// use ironfly_typed::*;
/// let mut resource = Patient::new().build().unwrap();
/// let mut patient = Patient::edit(&mut resource).unwrap();
/// let _ = patient.set(Patient::new());
/// ```
#[cfg(doctest)]
struct Mistakes;
