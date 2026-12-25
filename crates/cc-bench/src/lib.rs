//! Prepares tasks, runs experiments and checks the work.
//!
//! - [`tasks`]: where the tasks of a lab are.
//! - [`copy`]: a fresh copy of the beginning of a task, for one run.
//! - [`verify`]: the checks that decide whether the work is done, with the files that nobody was shown.
//! - [`check`]: whether a task is good for measuring: its beginning fails, and its reference passes.
//! - [`experiments`], [`plan`]: what somebody wants to know, and what will run for it.
//! - [`command`], [`load`]: programs that are not Claude Code, once or many at a time.
//! - [`run`]: runs an experiment, one place of its order after another.
//! - [`claude`]: Claude Code with a task, and how it is set up.
//! - `climb`: more and more runs of it at once, and when there should be no more.
//! - [`long`]: Claude Code for hours, with one piece of work after another, cuts and all.
//! - `own_lab`: the empty lab that each run has for itself, and who gives the turns to all that run at once.
//! - [`network`]: how far the provider was just before a run and just after it.
//! - [`permissions`]: arms where Claude Code may do anything, which somebody has to want.
//! - [`spends`]: commands that start Claude Code by themselves, which somebody pays.
//! - [`record`]: what is written down of a run.
//! - [`program`]: one program with a limit of time, that leaves nobody behind.
//! - [`stop`]: what happens after Ctrl-C.
//!
//! It starts Claude Code and does not steer it: how many agents there are, and what each one does, is for Claude.

pub mod check;
pub mod claude;
pub mod cli;
pub(crate) mod climb;
pub mod command;
pub mod copy;
pub mod experiments;
pub mod files;
pub mod git;
pub mod load;
pub mod long;
pub mod network;
pub(crate) mod own_lab;
pub mod permissions;
pub mod plan;
pub mod program;
pub mod record;
pub mod run;
pub mod simulate;
pub mod spends;
pub mod stop;
pub mod tasks;
pub mod verify;
