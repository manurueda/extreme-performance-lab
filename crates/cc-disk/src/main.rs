//! The program. What it does is in the library.

use clap::Parser;
use std::process::ExitCode;

fn main() -> ExitCode {
    match cc_disk::cli::run(cc_disk::cli::Cli::parse()) {
        Ok(code) => code,
        Err(problem) => {
            eprintln!("cc-disk: {problem:#}");
            ExitCode::from(2)
        }
    }
}
