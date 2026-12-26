//! The words that every part of the lab shares.
//!
//! Nothing here measures anything. It says how a measurement is written down, so that whoever measures and whoever
//! reads can be written, tested and replaced apart from each other:
//!
//! - [`event`]: something that happened, one line of JSON each. What the profiler writes and the reports read.
//! - [`measure`]: what a probe found out. Every program of the lab that measures prints these.
//! - [`experiment`]: what somebody wants to know, written before measuring.
//! - [`task`]: a piece of work for Claude Code, with the tests that decide whether it is done.
//! - [`run`]: how one run ended.
//! - [`incident`]: when something was wrong with the service, the network or the machine.
//! - [`environment`]: where it ran, to know which runs can be compared.
//! - [`kept`]: all that is in `data/` and `private/`, and until when.
//! - [`doc`]: an answer as people read it, in a terminal or in Markdown, with the numbers of [`say`].
//! - [`page`]: what all the pages of the lab look like.
//! - [`claude`]: what we know of Claude Code that it does not say itself.
//! - [`folder`]: files inside of a folder, without following a link out of it.
//! - [`socket`]: a socket whose other side has gone, which is not the same on a Mac and on Linux.
//!
//! Three rules hold everywhere:
//!
//! 1. What cannot be seen from outside is [`Observed::Unknown`], with the reason. It is never a zero, or a guess that
//!    looks like a measurement.
//! 2. Durations come from the monotonic clock, and UTC is only for putting things next to each other ([`clock`]).
//! 3. Prompts, arguments and results are kept as a size and a fingerprint, unless somebody asks for more ([`private`]).

pub mod claude;
pub mod clock;
pub mod doc;
pub mod environment;
pub mod event;
pub mod experiment;
pub mod folder;
pub mod id;
pub mod incident;
pub mod jsonl;
pub mod kept;
pub mod lab;
pub mod measure;
pub mod observed;
pub mod page;
pub mod private;
pub mod run;
pub mod say;
pub mod socket;
pub mod task;

pub use clock::{Clock, Stamp, SystemClock};
pub use event::{Body, Event};
pub use id::{AgentId, ExperimentId, HostId, RequestId, RunId, SessionId, TaskId, ToolCallId};
pub use observed::Observed;

/// What can go wrong when something of the lab is read or written.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The system said no.
    #[error("{path}: {source}")]
    File {
        /// Which file it was.
        path: std::path::PathBuf,
        /// What the system said.
        source: std::io::Error,
    },
    /// A file is there and does not say what it should.
    #[error("{path}: {problem}")]
    Content {
        /// Which file it was.
        path: std::path::PathBuf,
        /// What is wrong with it.
        problem: String,
    },
}

impl Error {
    /// The system said no about this file.
    pub fn file(path: impl Into<std::path::PathBuf>, source: std::io::Error) -> Self {
        Self::File { path: path.into(), source }
    }

    /// This file does not say what it should.
    pub fn content(path: impl Into<std::path::PathBuf>, problem: impl std::fmt::Display) -> Self {
        Self::Content { path: path.into(), problem: problem.to_string() }
    }
}

/// Reads a whole TOML file into one of our types.
pub fn read_toml<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Result<T, Error> {
    let text = std::fs::read_to_string(path).map_err(|source| Error::file(path, source))?;
    toml::from_str(&text).map_err(|problem| Error::content(path, problem))
}
