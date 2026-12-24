// As it was in 1.6.2, to compare with.
use crate::Error;
use crate::table::{find, number};

/// Something that holds for a row or does not.
#[derive(Debug, Clone, PartialEq)]
pub enum Condition {
    /// The field is exactly this text.
    Is { column: String, value: String },
    /// The field has this text inside.
    Contains { column: String, text: String },
    /// The field is a number under this one.
    Less { column: String, than: f64 },
    /// The field is a number over this one.
    Greater { column: String, than: f64 },
    /// Both hold. If the first does not, nobody looks at the second.
    And(Box<Condition>, Box<Condition>),
    /// One of them holds. If the first does, nobody looks at the second.
    Or(Box<Condition>, Box<Condition>),
    /// It does not hold.
    Not(Box<Condition>),
}

/// The field is exactly this text.
pub fn is(column: &str, value: &str) -> Condition {
    Condition::Is { column: column.to_owned(), value: value.to_owned() }
}

/// The field has this text inside.
pub fn contains(column: &str, text: &str) -> Condition {
    Condition::Contains { column: column.to_owned(), text: text.to_owned() }
}

/// The field is a number under this one.
pub fn less(column: &str, than: f64) -> Condition {
    Condition::Less { column: column.to_owned(), than }
}

/// The field is a number over this one.
pub fn greater(column: &str, than: f64) -> Condition {
    Condition::Greater { column: column.to_owned(), than }
}

impl Condition {
    /// This one and another one.
    pub fn and(self, other: Self) -> Self {
        Self::And(Box::new(self), Box::new(other))
    }

    /// This one or another one.
    pub fn or(self, other: Self) -> Self {
        Self::Or(Box::new(self), Box::new(other))
    }

    /// The contrary.
    pub fn negate(self) -> Self {
        Self::Not(Box::new(self))
    }

    pub(crate) fn check(&self, header: &[String]) -> Result<(), Error> {
        match self {
            Self::Is { column, .. }
            | Self::Contains { column, .. }
            | Self::Less { column, .. }
            | Self::Greater { column, .. } => find(header, column).map(drop),
            Self::And(a, b) | Self::Or(a, b) => a.check(header).and_then(|()| b.check(header)),
            Self::Not(inner) => inner.check(header),
        }
    }

    pub(crate) fn holds(&self, header: &[String], row: &[String]) -> Result<bool, Error> {
        Ok(match self {
            Self::Is { column, value } => row[find(header, column)?] == *value,
            Self::Contains { column, text } => row[find(header, column)?].contains(text.as_str()),
            Self::Less { column, than } => number(header, row, find(header, column)?)? < *than,
            Self::Greater { column, than } => number(header, row, find(header, column)?)? > *than,
            Self::And(a, b) => a.holds(header, row)? && b.holds(header, row)?,
            Self::Or(a, b) => a.holds(header, row)? || b.holds(header, row)?,
            Self::Not(inner) => !inner.holds(header, row)?,
        })
    }
}
