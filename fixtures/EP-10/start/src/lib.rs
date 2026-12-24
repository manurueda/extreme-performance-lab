//! Takes a table from one format to another.
#![forbid(unsafe_code)]

pub mod formats;
mod table;

pub use table::{Problem, Table};

/// A way to write a table as text. Each one is a module of `formats`, with a page in `formats/`.
pub struct Format {
    /// What it is called on the command line.
    pub name: &'static str,
    /// From text to a table.
    pub read: fn(&str) -> Result<Table, Problem>,
    /// From a table to text.
    pub write: fn(&Table) -> Result<String, Problem>,
}

/// From one format to another one.
pub fn convert(from: &Format, to: &Format, text: &str) -> Result<String, Problem> {
    (to.write)(&(from.read)(text)?)
}
