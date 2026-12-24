// As it was in 1.6.2, to compare with.
use crate::{Error, csv};

/// Names of columns, and rows with a field for each of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub(crate) header: Vec<String>,
    pub(crate) rows: Vec<Vec<String>>,
}

impl Table {
    /// Puts a table together. The lines of the errors are those that it would have as CSV, one for each row.
    pub fn new(header: Vec<String>, rows: Vec<Vec<String>>) -> Result<Self, Error> {
        if header.is_empty() {
            return Err(Error::Empty);
        }
        if let Some(index) = rows.iter().position(|row| row.len() != header.len()) {
            return Err(Error::WrongWidth { line: index + 2, expected: header.len(), found: rows[index].len() });
        }
        Ok(Self { header, rows })
    }

    /// Reads CSV.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let mut records = csv::read(text)?.into_iter();
        let header = records.next().ok_or(Error::Empty)?;
        Ok(Self { header, rows: records.collect() })
    }

    /// Writes CSV.
    pub fn to_csv(&self) -> String {
        let mut out = String::new();
        csv::write(&mut out, &self.header);
        self.rows.iter().for_each(|row| csv::write(&mut out, row));
        out
    }

    /// The names of the columns.
    pub fn header(&self) -> &[String] {
        &self.header
    }

    /// The rows, in order.
    pub fn rows(&self) -> &[Vec<String>] {
        &self.rows
    }

    /// Which column has this name. If there are two, the first one.
    pub fn column(&self, name: &str) -> Result<usize, Error> {
        find(&self.header, name)
    }
}

/// Which column has this name.
pub fn find(header: &[String], name: &str) -> Result<usize, Error> {
    header.iter().position(|column| column == name).ok_or_else(|| Error::UnknownColumn(name.to_owned()))
}

/// A field as a number.
pub fn number(header: &[String], row: &[String], column: usize) -> Result<f64, Error> {
    let value = &row[column];
    match value.trim().parse::<f64>() {
        Ok(number) if number.is_finite() => Ok(number),
        _ => Err(Error::NotANumber { column: header[column].clone(), value: value.clone() }),
    }
}
