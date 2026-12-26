//! Answers: what a run did, what an experiment says, what got worse, and all of it as a page.
//!
//! The numbers come from [`lab_stats`] and [`lab_trace`], and this puts them where people can read them. Three rules
//! hold in every answer: real, simulated and demo numbers are never in the same table; next to a time there is always
//! how many runs were accepted, of how many; and what nobody knows is said with its reason.
//!
//! - [`mod@run`]: one run, or one that goes on.
//! - [`mod@experiment`]: the arms of an experiment, and the verdict.
//! - [`levels`]: the same, by how many ran at once.
//! - [`mod@compare`]: two runs or two arms.
//! - [`mod@scoreboard`]: every arm of every experiment.
//! - [`mod@regressions`]: a metric over time, by version.
//! - [`mod@factorial`]: what each factor does.
//! - [`limits`]: what each part of a task could give at most, and what an account lets through.
//! - [`mod@waiting`]: what the wait for the first event is made of, guessed from many requests.
//! - [`page`]: the dashboard.
//! - [`prometheus`]: the latest results for Prometheus.
//! - [`demo`]: invented numbers.
//! - [`doc`]: an answer in a terminal or in Markdown, which is of the whole lab.

pub mod cli;
pub mod compare;
pub mod demo;
pub mod experiment;
pub mod factorial;
pub mod levels;
pub mod limits;
pub mod page;
pub mod prometheus;
pub mod regressions;
pub mod run;
pub mod say;
pub mod scoreboard;
pub mod waiting;

pub use lab_core::doc::{self, Doc, Style};
