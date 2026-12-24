//! The program. What it does is in the library.

use clap::Parser;
use std::process::ExitCode;

fn main() -> ExitCode {
    match cc_net::cli::run(cc_net::cli::Cli::parse()) {
        Ok(code) => code,
        Err(problem) => {
            eprintln!("cc-net: {problem:#}");
            ExitCode::from(2)
        }
    }
}
