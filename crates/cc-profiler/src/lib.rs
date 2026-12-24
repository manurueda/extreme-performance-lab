//! Collects what Claude Code does, from everywhere where it can be seen, into one file of events.
//!
//! - [`stream`]: what `claude -p --output-format stream-json` prints.
//! - [`hook`]: what Claude Code tells the programs that it starts at some moments of its work.
//! - [`otlp`]: its telemetry, with a receiver of our own.
//! - [`watch`]: the program and the machine, from outside.
//! - [`recorder`]: all of it in one `events.jsonl`, with the names of the run and of the computer.
//! - [`launch()`]: starts a program with all of that around it, and says what happened.
//!
//! Nobody decides here who is right when two of them say different things: that is of whoever reads.

pub mod hook;
pub mod launch;
pub mod moment;
pub mod otlp;
pub mod overhead;
pub mod recorder;
pub mod setup;
pub mod stream;
pub mod watch;
pub mod words;

pub use launch::{Finished, Input, Launch, Output, Stopped, launch};
pub use recorder::Recorder;
pub use stream::Parser;
