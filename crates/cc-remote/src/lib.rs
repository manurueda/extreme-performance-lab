//! Runs tools on other machines, and says when it is worth it.
//!
//! A command goes to another machine with the files that it reads, runs there in a folder of its own with a clean
//! environment, and what it makes comes back checked. Nothing has to be installed there: a shell, `tar` and `sha256sum`
//! or `shasum` are enough. Only content that the other machine does not have is sent.
//!
//! [`spread`] shares the tests or the programs of a Cargo workspace among several of them.
//!
//! It is for tools: compilers, tests, checks. It does not know what an agent is, and Claude Code stays here.

pub mod check;
pub mod compare;
pub mod hosts;
mod pack;
pub mod probe;
mod run;
pub mod spread;
mod ssh;

pub use hosts::{Host, Hosts};
pub use run::{Answer, Job, Times};
pub use ssh::Ssh;
