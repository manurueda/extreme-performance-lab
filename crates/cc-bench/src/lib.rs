//! Prepares tasks, runs experiments and checks the work.
//!
//! - [`tasks`]: where the tasks of a lab are.
//! - [`copy`]: a fresh copy of the beginning of a task, for one run.
//! - [`verify`]: the checks that decide whether the work is done, with the files that nobody was shown.
//! - [`check`]: whether a task is good for measuring: its beginning fails, and its reference passes.
//! - [`program`]: one program with a limit of time, that leaves nobody behind.
//! - [`stop`]: what happens after Ctrl-C.
//!
//! It starts Claude Code and does not steer it: how many agents there are, and what each one does, is for Claude.

pub mod check;
pub mod cli;
pub mod copy;
pub mod files;
pub mod git;
pub mod program;
pub mod stop;
pub mod tasks;
pub mod verify;
