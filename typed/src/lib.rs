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
//! A class holds no data, only a reference to a [`Resource`](ironfly::Resource) or [`Element`](ironfly::Element),
//! which `generic` gives. So both ways work on the same resource.

mod primitive;

pub use classes::*;
pub use primitive::{Boolean, Date, Decimal, Integer, Text, TimeOfDay};

/// Written by `build.rs`.
mod classes {
    use crate::{Boolean, Date, Decimal, Integer, Text, TimeOfDay};
    use ironfly::{Element, Resource};

    include!(concat!(env!("OUT_DIR"), "/classes.rs"));
}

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
#[cfg(doctest)]
struct Mistakes;
