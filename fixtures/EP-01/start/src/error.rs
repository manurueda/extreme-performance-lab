//! What can go wrong.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// Why something was not done.
#[derive(Debug)]
pub enum Error {
    /// A file could not be read or written.
    Io { path: PathBuf, source: io::Error },
    /// A file has something that we never write.
    Damaged { path: PathBuf, offset: u64, what: &'static str },
    /// The command is not one that we know.
    Syntax(String),
    /// Somebody wants to count with a value that is not a whole number.
    NotANumber { key: String },
    /// The result does not fit in 64 bits.
    TooLargeNumber,
    /// A key and its value do not fit in a record.
    TooLargeRecord { bytes: usize },
}

impl Error {
    pub fn io(path: &Path, source: io::Error) -> Self {
        Self::Io { path: path.to_owned(), source }
    }

    /// Whether the database cannot be used any more. The others are only of one command.
    pub fn is_fatal(&self) -> bool {
        matches!(self, Self::Io { .. } | Self::Damaged { .. })
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::Damaged { path, offset, what } => write!(f, "{} is damaged at byte {offset}: {what}", path.display()),
            Self::Syntax(what) => write!(f, "{what}"),
            Self::NotANumber { key } => write!(f, "the value of `{key}` is not a whole number"),
            Self::TooLargeNumber => write!(f, "the result does not fit in 64 bits"),
            Self::TooLargeRecord { bytes } => write!(f, "{bytes} bytes are too many for one key and its value"),
        }
    }
}

impl std::error::Error for Error {}
