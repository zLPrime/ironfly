//! Turns FHIR R4 resources into rows, as a [SQL on FHIR](https://build.fhir.org/ig/HL7/sql-on-fhir/en/) view describes.
//!
//! ```
//! use ironfly_table_maker::View;
//!
//! let view = r#"{"resource":"Patient","select":[{"column":[{"name":"id","path":"id"},{"name":"born","path":"birthDate"}]}]}"#;
//! let mut view = View::new(view).unwrap();
//! let header = view.csv_header();
//! let rows = view.rows(r#"{"resourceType":"Patient","id":"23","birthDate":"1974-12-25"}"#).unwrap();
//! assert_eq!(header + &rows.csv(), "id,born\n23,1974-12-25\n");
//! assert_eq!(rows.ndjson(), "{\"id\":\"23\",\"born\":\"1974-12-25\"}\n");
//! ```
//!
//! It only takes and gives text: files are for the programs that use it.
//! Start with `rows.rs`. `poc/table-maker/README.md` lists what a view can have. What it doesn't know is an error.

mod cell;
mod keys;
mod rows;
mod view;

pub use rows::Rows;
pub use view::View;
