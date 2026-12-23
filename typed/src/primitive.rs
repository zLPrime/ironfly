//! Primitives share seven classes.

use crate::{Extension, Primitive};
use ironfly::{DateTime, Element, Time};
use std::borrow::Cow;

macro_rules! primitive {
    (
        $(#[$doc:meta])* $class:ident
        $(, $(#[$value_doc:meta])* $value:ident: $type:ty = $read:ident)?
    ) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug)]
        pub struct $class<'a>(pub(crate) &'a Element);

        impl<'a> $class<'a> {
            /// The generic data it reads.
            pub fn generic(&self) -> &'a Element {
                self.0
            }

            /// Its exact text, without JSON escapes. `None` if it only has metadata.
            pub fn text(&self) -> Option<Cow<'a, str>> {
                self.0.text()
            }

            /// Its extensions, such as those in `_birthDate`.
            pub fn extension(&self) -> impl Iterator<Item = Extension<'a>> + use<'a> {
                self.0.all("extension").map(Extension)
            }

            $($(#[$value_doc])*
            pub fn $value(&self) -> Option<$type> {
                self.0.$read()
            })?
        }

        impl Primitive for $class<'_> {}
    };
}

primitive! {
    /// A `string`, `code`, `uri` or other text.
    Text
}

/// Text that can't have extensions: an `id`, `Extension.url` or `Narrative.div`.
#[derive(Clone, Copy, Debug)]
pub struct PlainText<'a>(pub(crate) &'a Element);

impl<'a> PlainText<'a> {
    /// The generic data it reads.
    pub fn generic(&self) -> &'a Element {
        self.0
    }

    /// Its exact text, without JSON escapes.
    pub fn text(&self) -> Option<Cow<'a, str>> {
        self.0.text()
    }
}

primitive! {
    /// A `boolean`.
    Boolean,
    /// `None` if it only has metadata.
    value: bool = as_bool
}
primitive! {
    /// An `integer`, `positiveInt` or `unsignedInt`.
    Integer,
    /// `None` if it only has metadata.
    value: i32 = as_i32
}
primitive! {
    /// A `decimal`.
    Decimal,
    /// Not exact: `75.50` is `75.5`. `None` if it only has metadata, or is too large for an `f64`.
    as_f64: f64 = as_f64
}
primitive! {
    /// A `date`, `dateTime` or `instant`.
    Date,
    /// As precise as its text. `None` if it only has metadata, or was written with JSON escapes.
    value: DateTime<'a> = as_date_time
}
primitive! {
    /// A `time`.
    TimeOfDay,
    /// `None` if it only has metadata, or was written with JSON escapes.
    value: Time<'a> = as_time
}
