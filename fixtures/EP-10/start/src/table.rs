use std::collections::BTreeSet;
use std::fmt;

/// Names of columns, and rows with a value for each one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    columns: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl Table {
    /// There is at least one column, all have a name, and no two have the same one. Every row is as long as that, and
    /// there is no control character but tabs and newlines in values, and none at all in names.
    pub fn new(columns: Vec<String>, rows: Vec<Vec<String>>) -> Result<Self, Problem> {
        if columns.is_empty() || columns.iter().any(String::is_empty) {
            return Err(Problem::new("a column has no name"));
        }
        if columns.iter().collect::<BTreeSet<_>>().len() != columns.len() {
            return Err(Problem::new("two columns have the same name"));
        }
        if columns.iter().any(|name| name.contains(char::is_control)) {
            return Err(Problem::new("there is a control character in the name of a column"));
        }
        for (at, row) in rows.iter().enumerate() {
            if row.len() != columns.len() {
                let (has, wants) = (row.len(), columns.len());
                return Err(Problem::new(format!("row {} has {has} values for {wants} columns", at + 1)));
            }
            if row.iter().any(|value| value.contains(|one: char| one.is_control() && one != '\n' && one != '\t')) {
                return Err(Problem::new(format!("there is a control character in row {}", at + 1)));
            }
        }
        Ok(Self { columns, rows })
    }

    /// The names of the columns.
    pub fn columns(&self) -> &[String] {
        &self.columns
    }

    /// The values, row by row.
    pub fn rows(&self) -> &[Vec<String>] {
        &self.rows
    }
}

/// Why a table cannot be read or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem(String);

impl Problem {
    /// In words for a person.
    pub fn new(what: impl Into<String>) -> Self {
        Self(what.into())
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(to)
    }
}

impl std::error::Error for Problem {}
