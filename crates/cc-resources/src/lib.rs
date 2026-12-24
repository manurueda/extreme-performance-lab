//! Turns for builds and tests, one jobserver for all of them, and services that are shared.
//!
//! It regulates the machine and knows nothing about agents: whoever asks gets a turn when there is room, in the order in
//! which they came.
//!
//! - [`client::Lease`]: a turn. [`client::lease`] asks for one, and it ends when it goes, however that happens.
//! - [`client::Held`]: a service that somebody else may be using too, for as long as you have it.
//! - [`server::Server`]: who gives the turns. [`queue`] is how it decides, and [`pool`] the jobserver.
//! - [`digest`]: a short answer from a long log.
//! - [`affected`]: which packages a change can break.

pub mod affected;
pub mod cli;
pub mod client;
pub mod contention;
pub mod digest;
pub mod execute;
pub mod folder;
pub mod pool;
pub mod protocol;
pub mod queue;
pub mod server;
pub mod services;
pub mod status;

pub use client::{Ask, Lease, lease};
pub use server::{Server, Settings};

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
