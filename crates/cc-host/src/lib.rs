//! The machine: processors, memory, heat, energy, priorities, and what one program costs.
//!
//! - [`Sampler`]: how the whole machine is.
//! - [`TreeSampler`]: how one program is, with all that it has started.
//! - [`environment()`]: where a run happens, to know which ones can be compared.
//! - [`measure`]: runs one command and says what it cost.
//! - [`host_id`] and [`boot_id`]: which machine, and since when it is on, without saying whose it is.
//!
//! It needs no root and changes nothing. What this system does not say, or says only to root, is not there: never a
//! zero. It is for macOS on Apple silicon first, and for Linux.

pub mod child;
pub mod cli;
pub mod environment;
pub mod guard;
pub mod identity;
pub mod inventory;
pub mod probe;
pub mod sampler;
#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod sys;
#[cfg(target_os = "macos")]
#[path = "mac/mod.rs"]
mod sys;
pub mod tree;

pub use child::{Finished, measure, measure_with};
pub use environment::environment;
pub use identity::{boot_id, host_id};
pub use sampler::{Sampler, free_space};
pub use tree::{TreeSampler, Who};

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
