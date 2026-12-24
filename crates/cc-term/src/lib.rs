//! Terminals, shells and multiplexers.
//!
//! - [`pty`]: a program inside of a terminal that is ours, to drive it and to see what it writes.
//! - [`processes`]: what a program and those that it started use.

pub mod processes;
pub mod pty;
pub mod size;

pub use size::Size;
