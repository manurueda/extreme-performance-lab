//! The answers, just as `--json` says them: here the sessions are read, chosen, put in order and added up.
//!
//! A session is always shown whole, with what it copied from the one that it goes on with. Only what adds up several of them
//! counts each thing once.

mod compare;
mod cost;
mod list;
mod show;
mod some;

pub use compare::compare;
pub use cost::{Costs, costs};
pub use list::{Listing, list, listed};
pub use show::show;

use crate::time::Period;

/// Which sessions somebody wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// Those of the projects with this in their name, in capitals or not.
    pub project: Option<String>,
    /// Those that did something in it that is not a copy. Whatever adds up several of them counts only what is in it.
    pub period: Period,
    /// The newest ones, and so many at most.
    pub limit: Option<usize>,
}
