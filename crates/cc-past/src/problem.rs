//! Why something could not be done, in words that anybody can see.
//!
//! What goes wrong here goes wrong with files that are private, so a failure says which option, which id and what the
//! system answered: never a path, a line, or a word of what was read. That is why no error of the standard library or of a
//! parser is passed on as it came. Of theirs only the [`ErrorKind`] is kept, or the number of the line.

use crate::model::{Unread, Which};
use crate::say::together;
use std::fmt;
use std::io::ErrorKind;

/// Why the program could not answer. With any of these it ends with 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The folder of `--from` is not there, or cannot be read.
    From(ErrorKind),
    /// The folder where Claude Code keeps its sessions is there, and cannot be read.
    Usual(ErrorKind),
    /// Nobody says where the folder of Claude Code is.
    Nowhere,
    /// What was typed cannot be an id. It may be a path, so it is not repeated.
    NotAnId,
    /// No session begins with this.
    Nobody(String),
    /// More than one session begins with this.
    Several {
        /// What was typed.
        typed: String,
        /// Some of them, five at most: `5f3c2a1b (2026-12-01 11:41)`.
        some: Vec<String>,
        /// How many there are besides those.
        more: usize,
    },
    /// Nothing of the session can be read.
    Unread(Unread),
    /// Nobody said or did anything in it.
    Empty {
        /// Its id.
        session: String,
        /// The lines that nobody can understand.
        broken: u64,
    },
    /// The table of prices cannot be used.
    Prices {
        /// `the file of --prices`, or the one of the lab.
        whose: &'static str,
        /// Where it is wrong, and not what it says there.
        what: String,
    },
    /// An option wants a day, and that is none.
    Date(&'static str),
    /// `lab.toml` cannot be used.
    Lab,
    /// The page cannot be written.
    Out(ErrorKind),
    /// `--out` is in a folder of Claude Code.
    Among,
    /// The answer cannot be written. Whoever was reading may have enough, and that is no problem.
    Print(ErrorKind),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::From(ErrorKind::NotFound) => write!(f, "the folder of --from is not there"),
            Self::From(why) => write!(f, "the folder of --from cannot be read: {}", reason(*why)),
            Self::Usual(why) => write!(f, "the folder of Claude Code cannot be read: {}", reason(*why)),
            Self::Nowhere => write!(f, "nobody says where the home is: set HOME, or use --from"),
            Self::NotAnId => write!(f, "that is not the beginning of an id"),
            Self::Nobody(typed) => write!(f, "no session begins with `{typed}`: `cc-past list` says them"),
            Self::Several { typed, some, more } => {
                write!(f, "{} sessions begin with `{typed}`", some.len() + more)?;
                if some.is_empty() { Ok(()) } else { write!(f, ": {}", together(some, *more)) }
            }
            Self::Unread(file) => write!(f, "{file}"),
            Self::Empty { session, broken: 0 } => {
                write!(f, "nobody said or did anything in session {}", short(session))
            }
            Self::Empty { session, broken } => {
                let lines = lab_core::say::many(usize::try_from(*broken).unwrap_or(usize::MAX), "broken line");
                write!(f, "there is nothing in session {} but {lines}", short(session))
            }
            Self::Prices { whose, what } => write!(f, "{whose} cannot be used: {what}"),
            Self::Date(option) => write!(f, "{option} wants a day, such as 2026-12-01"),
            Self::Lab => write!(f, "the `lab.toml` of the lab cannot be used"),
            Self::Out(why) => write!(f, "the file of --out cannot be written: {}", reason(*why)),
            Self::Among => write!(f, "--out is in a folder of Claude Code, and nothing is written there"),
            Self::Print(why) => write!(f, "the answer cannot be written: {}", reason(*why)),
        }
    }
}

impl std::error::Error for Problem {}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (session, why) = (short(&self.session), reason(self.why));
        match &self.what {
            Which::Main => write!(f, "session {session} cannot be read: {why}"),
            // With `--no-names`, one that somebody gave a name to has no id here.
            Which::Agent(id) if id.is_empty() && !crate::broken(150) => {
                write!(f, "an agent of session {session} cannot be read: {why}")
            }
            Which::Agent(id) => write!(f, "agent {id} of session {session} cannot be read: {why}"),
            Which::Agents => write!(f, "the agents of session {session} cannot be read: {why}"),
            Which::NameOf(id) if id.is_empty() => {
                write!(f, "the name of an agent of session {session} cannot be read: {why}")
            }
            Which::NameOf(id) => write!(f, "the name of agent {id} of session {session} cannot be read: {why}"),
        }
    }
}

/// What the system says, in its words. The names of the library are for whoever programs.
pub fn reason(why: ErrorKind) -> String {
    match why {
        ErrorKind::NotFound => "no such file or directory".to_owned(),
        ErrorKind::InvalidInput => "it is not a file".to_owned(),
        ErrorKind::IsADirectory => "it is a folder".to_owned(),
        other => other.to_string(),
    }
}

/// Eight letters of an id are enough for a message.
fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}
