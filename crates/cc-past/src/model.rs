//! What happened in a session, as its files say it: who worked, when, with which tools and with how many tokens.
//!
//! There is no place here for anything that was said, so nothing that comes after can let it out. Every name in it, from
//! that of a tool to that of the session, has been through [`crate::read::clean`].

use std::io::ErrorKind;
use std::iter::Sum;
use std::ops::AddAssign;
use std::sync::Arc;

/// Milliseconds. A moment is counted from 1970, in UTC.
pub type Ms = u64;

/// How the main agent is called, and its type.
pub const MAIN: &str = "main";

/// A session, as its files say.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Session {
    /// The name of its file, without `.jsonl`.
    pub id: String,
    /// The last folder of the path where it began, and only that one. If the main agent does not say it, it is that of the
    /// first one of the others that does. [`crate::read::Past::project`] and [`crate::read::Past::projects`] say the same.
    pub project: Option<String>,
    /// The main one is always there, and is the first. The others go by when something first happened to them, and then by
    /// their id. One whose file cannot be read is here too.
    pub agents: Vec<Agent>,
    /// How many lines are broken, in all of its files.
    pub broken: u64,
    /// The files that could not be read, or not to their end.
    pub unread: Vec<Unread>,
}

/// One agent, as its file says. What the file copied from another one of the session, as that of a fork does at the
/// beginning, is not here: it is of whoever did it first.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Agent {
    /// [`MAIN`], or what its file is called after `agent-`.
    pub id: String,
    /// What it was launched for, in the few words of whoever did it.
    pub name: Option<String>,
    /// [`MAIN`], or its type.
    pub kind: Option<String>,
    /// [`MAIN`] or an id. Nothing for the main one, or if nobody says it. Nor does this one go round in circles.
    pub parent: Option<String>,
    /// The call that launched it, and never one of its own. It does not go round in circles: from each agent you get to one
    /// without it.
    pub launch: Option<Launch>,
    /// The last one that its lines say, or else the one of the file beside.
    pub effort: Option<String>,
    /// What happened to it, as it was written: a clock that went back is still seen here.
    pub events: Vec<Event>,
    /// Its requests to the model, each one once in this file.
    pub requests: Vec<Request>,
    /// The tools that it called, each call once in this file.
    pub calls: Vec<Call>,
    /// Its file could not be read, or not to its end. It did what is here and maybe more, so nobody knows what it cost.
    pub unread: bool,
}

/// Where the call is that launched an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Launch {
    /// A place in [`Session::agents`].
    pub agent: usize,
    /// A place in the [`Agent::calls`] of that one.
    pub call: usize,
}

/// Something that happened to an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    /// When.
    pub at: Ms,
    /// What.
    pub what: What,
}

/// What happened to an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// Something came in for it.
    Message(Sender),
    /// It wrote something, or got a result.
    Work {
        /// That was a call or a result, so it has not finished.
        more: bool,
    },
    /// The person stopped it.
    Stopped,
}

/// Who sends a message to an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sender {
    /// Whoever is in front of the computer. A command that they typed counts if it is for the model.
    Person,
    /// The agent that launched it, or another one of the same session.
    Agent,
    /// Claude Code itself: an agent or a command has ended, or it is time to go on.
    Notice,
    /// Another session, a team or a channel.
    Peer,
}

/// A request to the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// What tells it from any other one, in every file. Nobody gets to see it.
    pub id: Arc<str>,
    /// When its first line was written.
    pub at: Ms,
    /// How many messages of the person come before it in its file, and so which round it is of, whatever the clock says. The
    /// person writes to the main agent, and in the files of the others it is always 0.
    pub round: usize,
    /// Who answered. `unknown` if its lines do not say it.
    pub model: Arc<str>,
    /// What its last line says that says it. Nothing: none of them does.
    pub tokens: Option<Tokens>,
}

/// A tool that an agent called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// Which one.
    pub tool: Arc<str>,
    /// When it was called.
    pub at: Ms,
    /// When its result came. Nothing: it did not finish.
    pub done: Option<Ms>,
    /// Its result says that it failed.
    pub failed: bool,
}

/// How many tokens. They add up, with `+=` and with `sum`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct Tokens {
    /// Read by the model, and in no cache.
    pub input: u64,
    /// Written by the model.
    pub output: u64,
    /// Read by the model from the cache.
    pub cache_read: u64,
    /// Read by the model, and put into the cache for five minutes.
    pub cache_write_5m: u64,
    /// Read by the model, and put into the cache for an hour.
    pub cache_write_1h: u64,
}

impl Tokens {
    /// All that the model had in front: everything but what it wrote.
    pub fn read(&self) -> u64 {
        [self.cache_read, self.cache_write_5m, self.cache_write_1h].into_iter().fold(self.input, u64::saturating_add)
    }
}

impl AddAssign for Tokens {
    fn add_assign(&mut self, other: Self) {
        // The numbers come from outside, and one that makes no sense does not stop the rest.
        self.input = self.input.saturating_add(other.input);
        self.output = self.output.saturating_add(other.output);
        self.cache_read = self.cache_read.saturating_add(other.cache_read);
        self.cache_write_5m = self.cache_write_5m.saturating_add(other.cache_write_5m);
        self.cache_write_1h = self.cache_write_1h.saturating_add(other.cache_write_1h);
    }
}

impl Sum for Tokens {
    fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
        all.fold(Self::default(), |mut sum, one| {
            sum += one;
            sum
        })
    }
}

/// A file that could not be read, or not to its end. It says so without its path:
/// `agent a90c1f of session 08d6e3fa cannot be read: permission denied`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    /// The id of the session.
    pub session: String,
    /// Which of its files.
    pub what: Which,
    /// What the system says.
    pub why: ErrorKind,
}

/// Which file of a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Which {
    /// The one of the session itself.
    Main,
    /// That of one of its agents, by its id.
    Agent(String),
    /// A folder with some of its agents.
    Agents,
    /// The one that says how an agent is called, by its id. The work and the money of that agent are known.
    NameOf(String),
}

impl Which {
    /// Whether there can be work in it, and with it money. If one of these cannot be read, nobody knows how much there was.
    pub fn has_work(&self) -> bool {
        match self {
            Self::Main | Self::Agent(_) | Self::Agents => true,
            Self::NameOf(_) => false,
        }
    }
}
