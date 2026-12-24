// As it was in 1.6.2, to compare with.
use crate::Error;
use crate::table::{find, number};

/// How to make a new field from two others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Formula {
    /// One plus the other.
    Sum(String, String),
    /// One minus the other.
    Difference(String, String),
    /// One times the other.
    Product(String, String),
    /// One text, something in between, and the other one.
    Joined(String, String, String),
}

/// One plus the other.
pub fn sum(a: &str, b: &str) -> Formula {
    Formula::Sum(a.to_owned(), b.to_owned())
}

/// One minus the other.
pub fn difference(a: &str, b: &str) -> Formula {
    Formula::Difference(a.to_owned(), b.to_owned())
}

/// One times the other.
pub fn product(a: &str, b: &str) -> Formula {
    Formula::Product(a.to_owned(), b.to_owned())
}

/// One text, something in between, and the other one.
pub fn joined(a: &str, between: &str, b: &str) -> Formula {
    Formula::Joined(a.to_owned(), between.to_owned(), b.to_owned())
}

impl Formula {
    /// Its two columns.
    pub(crate) fn columns(&self, header: &[String]) -> Result<(usize, usize), Error> {
        let (Self::Sum(a, b) | Self::Difference(a, b) | Self::Product(a, b) | Self::Joined(a, _, b)) = self;
        Ok((find(header, a)?, find(header, b)?))
    }

    pub(crate) fn value(&self, header: &[String], row: &[String], (a, b): (usize, usize)) -> Result<String, Error> {
        let numbers = || Ok((number(header, row, a)?, number(header, row, b)?));
        Ok(match self {
            Self::Sum(..) => numbers().map(|(a, b)| a + b)?.to_string(),
            Self::Difference(..) => numbers().map(|(a, b)| a - b)?.to_string(),
            Self::Product(..) => numbers().map(|(a, b)| a * b)?.to_string(),
            Self::Joined(_, between, _) => format!("{}{between}{}", row[a], row[b]),
        })
    }
}
