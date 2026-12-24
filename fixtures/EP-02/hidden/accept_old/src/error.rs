// As it was in 1.6.2, to compare with.
use std::fmt;

/// What can be wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// There is not even a header.
    Empty,
    /// A quote is opened in the row that begins in this line, and nobody closes it.
    UnclosedQuote { line: usize },
    /// After the quote that closes a field there is something else, in the row that begins in this line.
    AfterQuote { line: usize },
    /// The row that begins in this line has not as many fields as the header.
    WrongWidth { line: usize, expected: usize, found: usize },
    /// Nobody has a column with this name.
    UnknownColumn(String),
    /// There is one with this name already.
    DuplicateColumn(String),
    /// Somebody wants to calculate with something that is not a number.
    NotANumber { column: String, value: String },
    /// A stage that is not ours says that it cannot.
    Stage { name: String, reason: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "there is no header"),
            Self::UnclosedQuote { line } => write!(f, "line {line}: a quote is not closed"),
            Self::AfterQuote { line } => write!(f, "line {line}: there is something after a quote that closes"),
            Self::WrongWidth { line, expected, found } => {
                write!(f, "line {line}: {found} fields, and the header has {expected}")
            }
            Self::UnknownColumn(name) => write!(f, "there is no column `{name}`"),
            Self::DuplicateColumn(name) => write!(f, "there is a column `{name}` already"),
            Self::NotANumber { column, value } => write!(f, "`{value}` in `{column}` is not a number"),
            Self::Stage { name, reason } => write!(f, "{name}: {reason}"),
        }
    }
}

impl std::error::Error for Error {}
