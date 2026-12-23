//! A class for each R4 type, over the generic tree of [`ironfly`]. The compiler checks names and types.

mod primitive;

pub use primitive::{Boolean, Date, Decimal, Integer, Text, TimeOfDay};
