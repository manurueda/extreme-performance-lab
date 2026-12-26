//! What can go wrong. Whoever reads an error can be somebody else, so none of these has a place for a path or for
//! something that a file has inside. The system says why, and its message is only used by its kind: the whole one can
//! have the path.

use std::io::ErrorKind;

/// How many ids of sessions an error says.
const MOST: usize = 10;

/// Why something among the conversations could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Why {
    /// It is a link, that can go anywhere.
    #[error("it is a link, and none is followed")]
    Link,
    /// It is a pipe or a socket, or a folder where a file should be.
    #[error("it is not a file")]
    Strange,
    /// It is below more folders than anybody has.
    #[error("it is in too many folders")]
    Deep,
    /// What the system says.
    #[error("{0}")]
    System(ErrorKind),
}

/// What could not be done.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Problem {
    /// There is no folder to read from.
    #[error("nobody says where Claude Code has its files: set HOME, or use --from")]
    NoHome,
    /// The folder with the conversations cannot be read.
    #[error("the folder with the conversations: {0}. --from says where it is")]
    Folder(ErrorKind),
    /// The folder of a project cannot be read. Its name is a path, so it is not said.
    #[error("the folder of one project: {0}")]
    Project(Why),
    /// The file of a session cannot be read.
    #[error("the session {session}: {why}")]
    Session {
        /// Its id.
        session: String,
        /// Why.
        why: Why,
    },
    /// A folder with agents of a session cannot be read.
    #[error("the agents of the session {session}: {why}")]
    Agents {
        /// The id of the session.
        session: String,
        /// Why.
        why: Why,
    },
    /// A session has a file that would be of an agent, and Claude Code would not call it so. Its name can be anything, so
    /// it is not said.
    #[error("an agent of the session {0}: its file has a name that is not of Claude Code")]
    Stranger(String),
    /// The file of an agent cannot be read.
    #[error("the agent {agent} of the session {session}: {why}")]
    Agent {
        /// The id of the session.
        session: String,
        /// The id of the agent.
        agent: String,
        /// Why.
        why: Why,
    },
    /// The file that says what an agent is called cannot be read.
    #[error("what the agent {agent} of the session {session} is called: {why}")]
    Name {
        /// The id of the session.
        session: String,
        /// The id of the agent.
        agent: String,
        /// Why.
        why: Why,
    },
    /// No session has an id that begins like this.
    #[error("no session has an id that begins with `{0}`: `cc-past list` says which ones there are")]
    Nobody(String),
    /// Several do.
    #[error("{} sessions have an id that begins with `{said}`: {}", .ids.len(), first(.ids))]
    Several {
        /// What somebody said.
        said: String,
        /// All of them.
        ids: Vec<String>,
    },
    /// The file with the prices cannot be read.
    #[error("the file with the prices: {0}")]
    NoPrices(ErrorKind),
    /// The file with the prices is not right.
    #[error(
        "the file with the prices is not right{}: each model has input, output, cache_read, cache_write_5m and \
         cache_write_1h, in dollars for a million tokens, and nothing else. A name with a dot, a colon or \
         another mark goes in quotes",
        near(.line)
    )]
    Prices {
        /// In which line, from 1, if somebody knows.
        line: Option<usize>,
    },
    /// The lab cannot be opened.
    #[error("the file lab.toml of the lab: {0}")]
    Lab(ErrorKind),
    /// The folder where the page goes is not there, or nobody can look at it.
    #[error("the folder for the page: {0}. --out says where it goes, and no folder is made")]
    NoPlace(ErrorKind),
    /// The page cannot be written.
    #[error("the page: {0}. --out says which file it is")]
    Page(ErrorKind),
    /// The page would be where Claude Code has its files.
    #[error("the page cannot go in the folder of the conversations: nothing is written there")]
    Inside,
}

fn first(ids: &[String]) -> String {
    let more = if ids.len() > MOST { ", …" } else { "" };
    format!("{}{more}", ids[..ids.len().min(MOST)].join(", "))
}

fn near(line: &Option<usize>) -> String {
    line.map(|line| format!(" near line {line}")).unwrap_or_default()
}

/// Why something of the lab failed, without the path that it says.
pub fn why(problem: &lab_core::Error) -> ErrorKind {
    match problem {
        lab_core::Error::File { source, .. } => source.kind(),
        lab_core::Error::Content { .. } => ErrorKind::InvalidData,
    }
}
