//! `formats/properties.md`

use crate::{Format, Problem, Table};

pub const FORMAT: Format = Format { name: "properties", read, write };

fn read(_text: &str) -> Result<Table, Problem> {
    Err(Problem::new("not written yet"))
}

fn write(_table: &Table) -> Result<String, Problem> {
    Err(Problem::new("not written yet"))
}
