//! The door of the lab, and the register of what was decided.
//!
//! - [`register`]: the experiments that people have written, and what of them may not change any more.
//! - [`ledger`]: the life of an experiment, one file for each thing that happened, and which step comes next.
//! - [`evidence`]: from the runs to what is written in the register.
//! - [`person`]: whether there is somebody at the terminal.
//! - [`change`]: the files that an experiment wants to change, as they have to be before and after.
//! - [`touches`]: what of them wants a yes of its own.
//! - [`unseen`]: what nobody has looked at when a person approves, that wants one too.
//! - [`adopt`]: puts them there, and brings back what there was.
//! - [`files`]: several files at once, all of them or none.
//! - [`redact`] and [`diff`]: what changes, without secrets.
//! - [`status`], [`stale`] and [`card`]: how the programme goes, what has to be measured again, and one experiment whole.
//! - [`init`], [`doctor`] and [`siblings`]: a lab ready to work, what is missing, and the other programs.

pub mod adopt;
pub mod card;
pub mod change;
pub mod cli;
pub mod diff;
pub mod doctor;
pub mod evidence;
pub mod files;
pub mod init;
pub mod ledger;
pub mod person;
pub mod redact;
pub mod register;
pub mod siblings;
pub mod stale;
pub mod status;
pub mod touches;
pub mod unseen;

/// It could be done, and the answer is no.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, serde::Serialize)]
#[error("{refused}:\n  - {}", .missing.join("\n  - "))]
pub struct Refused {
    /// What was not done.
    pub refused: String,
    /// Why, or what is missing for it. One line each.
    pub missing: Vec<String>,
}

impl Refused {
    /// Nothing if nothing is missing.
    pub fn unless_empty(refused: impl Into<String>, missing: Vec<String>) -> Result<(), Self> {
        if missing.is_empty() { Ok(()) } else { Err(Self { refused: refused.into(), missing }) }
    }

    /// For one reason.
    pub fn because(refused: impl Into<String>, why: impl Into<String>) -> Self {
        Self { refused: refused.into(), missing: vec![why.into()] }
    }
}
