//! The telemetry of Claude Code, and of anybody else who speaks OpenTelemetry (OTLP over HTTP).

pub mod allow;
pub mod decode;
pub mod forward;
pub mod normal;
pub mod prometheus;
pub mod receiver;

pub use receiver::{Options, Receiver};

/// The three kinds of telemetry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Signal {
    /// Spans.
    Traces,
    /// Events.
    Logs,
    /// Numbers.
    Metrics,
}

impl Signal {
    /// All of them.
    pub const ALL: [Self; 3] = [Self::Traces, Self::Logs, Self::Metrics];

    /// Where it goes, in the address of a receiver.
    pub fn path(self) -> &'static str {
        match self {
            Self::Traces => "/v1/traces",
            Self::Logs => "/v1/logs",
            Self::Metrics => "/v1/metrics",
        }
    }

    /// Its name in our own numbers.
    pub fn name(self) -> &'static str {
        &self.path()[4..]
    }
}
