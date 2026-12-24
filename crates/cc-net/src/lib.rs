//! What is between this computer and a server, measured one step at a time.
//!
//! - [`dns`], [`tcp`], [`tls`], [`http`]: each step of a request, new and used again.
//! - [`path`]: how far a server is, and how steady the way to it.
//! - [`route`]: which hops are in between, and whether the way is still the same.
//! - [`near`]: the same in a few connections, for whoever measures something else.
//! - [`stream`] and [`sse`]: what it costs to write, carry and read the events of an answer, on this computer alone.
//! - [`upload`]: what it costs to write, compress and send a request.
//! - [`plan`]: takes turns in a drawn order, so that no one is measured always at the good moment.
//! - [`reach`]: which way out this computer uses.
//! - [`watch`]: the same for hours.
//! - [`tunnel`]: sends what another program asks for through the interface that somebody chose.
//!
//! Two things hold everywhere. No credential is ever sent: there is no way to give one. And nobody knows from here
//! where a model runs: what answers a connection is the door of the provider, and what is behind it cannot be seen.

pub mod arm;
pub mod cli;
pub mod dns;
pub mod failure;
pub mod http;
pub mod icmp;
pub mod near;
pub mod path;
pub mod plan;
pub mod reach;
pub mod route;
pub mod sse;
pub mod stream;
pub mod target;
pub mod tcp;
pub mod tls;
pub mod tunnel;
pub mod units;
pub mod upload;
pub mod watch;

/// What whoever reads the numbers of a server that is not here has to know.
pub const DOOR: &str =
    "this is the distance to whatever answers the connection; nobody knows from here where the model runs";
