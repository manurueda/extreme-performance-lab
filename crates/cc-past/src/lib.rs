//! Where the time and the money went of the sessions of Claude Code that somebody already had.
//!
//! Claude Code leaves a file for each session, and one for each of its agents. Nothing is started again, nothing is
//! written there, and nothing that was said gets past [`read`]:
//!
//! - [`read`]: from the files to [`facts`]. It is the only part that sees what was said, and it keeps none of it.
//! - [`facts`]: who got a message, who wrote, what was asked of the model and which tools were used, and when.
//! - [`count`]: from the facts to the numbers. Only arithmetic: no disk, no clock, no environment.
//! - [`answer`]: what each command answers, as it goes to JSON.
//! - [`cli`]: the commands, for a terminal and in JSON.
//! - [`page`]: one session, to look at.
//! - [`tell`]: what those two say to a person in the same way.
//! - [`problem`]: what can go wrong, without a path and without anything that a file has inside.
//! - [`example`]: two sessions that somebody made up, with their numbers. For tests.
//!
//! The README of this crate says what each number is, and what it cannot know.

pub mod answer;
pub mod cli;
pub mod count;
pub mod example;
pub mod facts;
pub mod page;
pub mod problem;
pub mod read;
pub mod tell;
