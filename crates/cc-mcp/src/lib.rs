//! MCP servers: what they cost, whether they can be trusted, whether one can take the place of another, and how several
//! sessions can share one.
//!
//! - [`config`] reads where Claude Code has its servers, [`catalog`] looks at them, and [`audit`] judges them, with what [`answers`], [`repeats`]
//!   and [`concurrency`] say.
//! - [`client`] speaks both ages of the protocol, and [`load`], [`probe`], [`obeys`] and [`compare`] measure
//!   with it.
//! - [`proxy`] keeps servers alive and shares them between sessions.
//! - [`serve`] is a server of our own over `cc-index`, and [`testserver`] one that misbehaves.
//!
//! Nothing here starts a server by itself: whoever calls has the leave of the user for that. And nothing here prints the
//! value of a variable or of a header.

pub mod answers;
pub mod archive;
pub mod audit;
pub mod cases;
pub mod catalog;
pub mod client;
pub mod compare;
pub mod concurrency;
pub mod config;
mod http;
pub mod load;
pub mod needs;
pub mod obeys;
mod plugins;
pub mod probe;
pub mod process;
pub mod protocol;
pub mod proxy;
pub mod queue;
pub mod repeats;
pub mod rpc;
pub mod schema;
pub mod serve;
pub mod server;
mod spent;
mod sse;
pub mod testserver;
pub mod usage;
