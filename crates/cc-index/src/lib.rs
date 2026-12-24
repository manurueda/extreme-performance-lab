//! One index of the code for each revision.
//!
//! An [`Index`](index::Index) answers where a text, a definition or a use of a name is, and says which revision that is
//! true of. It is made of pieces by the content of each file, so a new commit or another worktree only reads what is
//! different. It looks at the files again before each answer, so what nobody has committed counts too, and nobody gets
//! the answer of another revision.
//!
//! [`compare`] asks the same questions to other tools, to know when this is worth it and when it is not.

pub mod compare;
pub mod files;
pub mod filter;
mod git;
pub mod index;
mod lsp;
pub mod pattern;
pub mod pieces;
mod process;
pub mod symbols;
pub mod table;
pub mod verify;

pub use files::{Revision, Source};
pub use filter::Filter;
pub use index::{Answer, Index, Match, Name, Page, Store, Symbol};
pub use pattern::Options;

/// How many tokens this many bytes of code or JSON are, more or less: one for every 3.5 bytes. Only the provider knows
/// how many they are, so this is good to compare two answers and not to say what one costs.
pub fn estimated_tokens(bytes: u64) -> u64 {
    (bytes * 2).div_ceil(7)
}
