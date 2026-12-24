//! Disks, clones and worktrees: how fast they are, and how much they really take.
//!
//! - [`io`]: reading and writing, in order and not, and what it costs to be sure that something is written.
//! - [`tree`]: copying a folder by sharing its blocks, or byte by byte.
//! - [`space`]: how much trees that share blocks take together, which is less than what `du` says.
//! - [`worktree`]: worktrees of Git that are ready to work, and that are not removed with work inside.
//! - [`hook`]: those worktrees for Claude Code, when it asks for one.
//! - [`compare`]: clones, copies and worktrees against each other.
//! - [`search`]: what Spotlight does when many files appear.
//!
//! What a probe writes is in a folder of its own, that goes when it ends or when somebody stops it.

pub mod cli;
pub mod compare;
pub mod git;
pub mod hook;
pub mod io;
pub mod run;
pub mod scratch;
pub mod search;
pub mod space;
pub mod stop;
pub mod tree;
pub mod units;
pub mod volume;
pub mod worktree;
