//! Where the time and the money of past sessions of Claude Code went.
//!
//! It reads the files that Claude Code leaves on this computer. It starts nothing, changes nothing there, and nothing that
//! was said gets out. What is read goes one way, and each part knows only the one before:
//!
//! - [`read`]: from the files to a [`model::Session`], that has no place for what was said.
//! - [`mod@time`]: when each agent worked, what each tool took, and whom the end was waiting for.
//! - [`money`]: what the requests cost, each one once.
//! - [`answer`]: the answers of [`json`], just as `--json` says them.
//! - [`names`]: the same answers with a number in the place of each name.
//! - [`text`] and [`mod@page`]: the same answers for people.
//!
//! [`say`] and [`problem`] have the words for a cost, a moment or a failure. Only [`cli`] prints, and only it looks at the
//! options, the variables and the clock of this computer: all the others are told what they need.

pub mod answer;
pub mod cli;
pub mod json;
pub mod model;
pub mod money;
pub mod names;
pub mod page;
pub mod problem;
pub mod read;
pub mod say;
pub mod text;
pub mod time;

/// Which thing is broken on purpose, to see which test notices.
pub fn broken(which: u32) -> bool {
    static WHICH: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *WHICH.get_or_init(|| std::env::var("CC_PAST_BREAK").ok().and_then(|one| one.parse().ok()).unwrap_or(0)) == which
}
