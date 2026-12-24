//! What is said over the socket: one JSON object on each line, with its version.
//!
//! A connection asks for one thing. While it is open it has what it asked for, and when it closes it has it no more, so
//! nobody can keep a turn by dying.

use crate::services::Spec;
use crate::status::Status;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::io::{self, BufRead, Read, Write};

/// The version of the lines. Another one is not understood, and that is said.
pub const VERSION: u32 = 1;

/// The longest line that we read.
const LONGEST: u64 = 1 << 20;

/// A line, with its version.
#[derive(Debug, Serialize, Deserialize)]
struct Line<T> {
    v: u32,
    #[serde(flatten)]
    what: T,
}

/// What a client says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    /// Wants a turn.
    Acquire {
        /// How many processors it keeps busy for sure. What is left over is shared through the jobserver.
        cpus: u32,
        /// How much memory it may need.
        memory_bytes: u64,
        /// What it is, for people.
        label: String,
        /// Of which run of the lab.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        run: Option<String>,
    },
    /// Its command runs, as this process.
    Started {
        /// The number of the process.
        pid: u32,
    },
    /// Its command has ended.
    Finished {
        /// With what. Nothing if a signal ended it.
        exit_code: Option<i32>,
    },
    /// Wants a service to be there.
    Hold {
        /// Its name. Everybody who says the same name shares it.
        name: String,
        /// How to start it.
        spec: Spec,
    },
    /// Wants to know how things are.
    Status,
    /// Wants the server to end when nobody has a turn or a service. The answer says whether it will.
    Stop,
}

/// What the server says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Reply {
    /// Not yet. It is said again now and then, if the reason changes.
    Queued {
        /// The number of whoever asked.
        ticket: u64,
        /// How many are before.
        ahead: usize,
        /// Why not yet.
        why: String,
    },
    /// Go.
    Granted {
        /// The number of whoever asked.
        ticket: u64,
        /// How many processors it has for sure.
        cpus: u32,
        /// How long it waited, in milliseconds.
        waited_ms: f64,
        /// The path of the jobserver.
        jobserver: String,
    },
    /// The service is there.
    Ready {
        /// Its first process.
        pid: u32,
    },
    /// How things are.
    Status(Box<Status>),
    /// The server ends.
    Stopping,
    /// No, and this is why.
    Refused {
        /// In words.
        problem: String,
    },
}

/// Writes one line, whole.
pub fn write<T: Serialize>(mut to: impl Write, what: &T) -> io::Result<()> {
    let mut line = serde_json::to_vec(&Line { v: VERSION, what })?;
    line.push(b'\n');
    to.write_all(&line)
}

/// Reads one line. Nothing if the other one has closed.
pub fn read<T: DeserializeOwned>(from: &mut impl BufRead) -> io::Result<Option<T>> {
    let mut line = Vec::new();
    let count = from.take(LONGEST).read_until(b'\n', &mut line)?;
    if count == 0 {
        return Ok(None);
    }
    if line.last() != Some(&b'\n') {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "a line that is cut, or too long"));
    }
    let bad = |problem: String| io::Error::new(io::ErrorKind::InvalidData, problem);
    // The version first: what comes with another one can be anything.
    #[derive(Deserialize)]
    struct Version {
        v: u32,
    }
    let version: Version = serde_json::from_slice(&line).map_err(|_| bad("not a line of ours".to_owned()))?;
    if version.v != VERSION {
        return Err(bad(format!("version {} of the lines, and this is {VERSION}", version.v)));
    }
    serde_json::from_slice::<Line<T>>(&line).map(|line| Some(line.what)).map_err(|problem| bad(problem.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read() {
        let mut bytes = Vec::new();
        let ask = Request::Acquire { cpus: 2, memory_bytes: 5, label: "a\nb".into(), run: None };
        write(&mut bytes, &ask).unwrap();
        write(&mut bytes, &Request::Status).unwrap();
        assert!(bytes.starts_with(br#"{"v":1,"op":"acquire","cpus":2"#));
        let mut from = bytes.as_slice();
        assert_eq!(read::<Request>(&mut from).unwrap(), Some(ask));
        assert_eq!(read::<Request>(&mut from).unwrap(), Some(Request::Status));
        assert_eq!(read::<Request>(&mut from).unwrap(), None);
    }

    #[test]
    fn what_is_not_ours_is_said() {
        let problem = |text: &str| read::<Request>(&mut text.as_bytes()).unwrap_err().to_string();
        assert!(problem("{\"v\":2,\"op\":\"x\"}\n").contains("version 2"));
        assert!(problem("hello\n").contains("not a line"));
        assert!(problem("{\"v\":1,\"op\":\"dance\"}\n").contains("dance"));
        assert!(problem("{\"v\":1").contains("cut"));
        assert!(problem(&"x".repeat(2 << 20)).contains("too long"));
    }
}
