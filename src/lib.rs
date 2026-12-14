#![doc = include_str!("../README.md")]

mod json;
mod meta;
mod model;
mod parser;
mod primitive;

pub use model::Resource;
pub use parser::parse;

/// What is wrong with the input, and where.
#[derive(Debug)]
pub struct Error {
    pub category: &'static str,
    pub path: String,
    pub message: String,
}
