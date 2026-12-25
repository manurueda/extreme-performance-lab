//! Results of commands, by the content of everything that they depend on.
//!
//! Many agents build and test the same thing. The first one does the work, and whoever asks for exactly the same gets
//! what it made: files, output and exit code. *Exactly the same* is a [`Key`]: the command, the variables that it gets,
//! the content of its inputs, the commit, the configuration, the tools and the lock files. Any change is another key, so
//! nothing has to be invalidated.
//!
//! The command only gets the variables that are in the key. So a result cannot depend in silence on one that nobody
//! named. On files we have to believe whoever asks: that is why one of every so many hits runs again and is compared.

pub mod files;
pub mod gc;
mod key;
pub mod probe;
pub mod process;
mod run;
mod rust;
mod shelf;
mod tools;

pub use key::{Ask, Key, Snapshot, changes};
pub use run::{Answer, Explanation, How, State};
pub use shelf::{Blob, Cache, Kept, Made, Output, Stats};
