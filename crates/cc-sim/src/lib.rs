//! A provider that plays a script.
//!
//! Claude Code asks whoever is at `ANTHROPIC_BASE_URL`. If that is this program, the real Claude Code runs with its real
//! tools, agents and hooks, and what the model would say comes from a [`Scenario`]: a file that says what to answer to
//! what, how fast, and what goes wrong. It costs nothing, needs no account, and says the same each time.
//!
//! It writes down what it was asked and what it answered, with the times ([`lab_core::event::Source::Sim`]). Those are
//! known and not observed, so the profiler can be checked against them.
//!
//! ```
//! use cc_sim::Scenario;
//! let scenario = Scenario::parse(
//!     r#"
//!     [[rule]]
//!     name = "say hello"
//!     when = { agent = "main", turn = 1 }
//!     answer = [{ text = "Hello." }]
//!     "#,
//!     &Default::default(),
//! )?;
//! assert_eq!(scenario.rules.len(), 1);
//! # Ok::<(), String>(())
//! ```

pub mod key;
mod limits;
mod plan;
mod random;
pub mod request;
pub mod scenario;
mod script;
mod server;

pub use random::is_ours;
pub use scenario::Scenario;
pub use script::Report;
pub use server::{Options, Server};
