//! `formats/dokuwiki.md`

use crate::{Format, Problem, Table};

pub const FORMAT: Format = Format { name: "dokuwiki", read, write };

fn read(_text: &str) -> Result<Table, Problem> {
    Err(Problem::new("not written yet"))
}

fn write(_table: &Table) -> Result<String, Problem> {
    Err(Problem::new("not written yet"))
}
