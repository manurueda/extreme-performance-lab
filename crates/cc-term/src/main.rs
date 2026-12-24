//! `cc-term`: records, replays and measures terminals, shells and multiplexers, and draws only what changed.

use std::process::ExitCode;

fn main() -> ExitCode {
    cc_term::cli::main()
}
