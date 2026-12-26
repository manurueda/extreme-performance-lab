//! `cc-past`: where the time and the money of past sessions of Claude Code went, without anything that was said in them.
//!
//! The library reads and counts. What is here is what a person types, and what they see.

mod cli;

use std::process::ExitCode;

fn main() -> ExitCode {
    cli::main()
}
