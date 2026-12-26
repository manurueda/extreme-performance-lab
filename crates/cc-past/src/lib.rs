//! Where the time and the money went of the sessions of Claude Code that somebody has had.
//!
//! Claude Code leaves a file for each session, and one for each agent that a session launched. This reads them and says
//! numbers. Nothing of what somebody said, asked or did is in any answer, and nothing is written where they are.
//!
//! - [`folder`]: where the sessions are.
//! - [`session`]: a session put together from its files.
//! - [`choose`]: which ones somebody asks about.
//! - [`money`]: tokens, prices and costs.
//! - [`summary`], [`detail`] and [`cost`]: the numbers of a session, of what is inside of it, and of many of them.
//! - [`names`]: numbers in the place of names.
//! - [`tell`] and [`page`]: the answers for people.

pub mod choose;
pub mod cli;
pub mod cost;
pub mod detail;
pub mod folder;
mod line;
pub mod money;
pub mod names;
pub mod page;
mod path;
pub mod session;
pub mod summary;
pub mod tell;
mod track;
pub mod when;
