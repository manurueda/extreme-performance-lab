//! What `--json` says, field by field. The terminal and the page say the same, so they are made out of this too.
//!
//! Times are whole milliseconds, moments are in UTC, and what nobody knows is `null`: never a zero.

use crate::model::{Ms, Tokens, Unread};
use clap::ValueEnum;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use lab_trace::math::Span;
use serde::{Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;

/// A moment. It is written as `2026-12-01T10:00:00.000Z`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Utc(pub Ms);

impl Utc {
    /// The same moment for a calendar. One that no calendar has is the last one that there is.
    pub fn stamp(self) -> Timestamp {
        i64::try_from(self.0).ok().and_then(|ms| Timestamp::from_millisecond(ms).ok()).unwrap_or(Timestamp::MAX)
    }
}

impl fmt::Display for Utc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let at = TimeZone::UTC.to_datetime(self.stamp());
        write!(f, "{:04}-{:02}-{:02}T", at.year(), at.month(), at.day())?;
        write!(f, "{:02}:{:02}:{:02}.{:03}Z", at.hour(), at.minute(), at.second(), self.0 % 1000)
    }
}

impl Serialize for Utc {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(self)
    }
}

/// What some requests cost, in dollars.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Cost {
    /// All of it. Nothing, if one of the models has no price, if a request does not say its tokens, or if nothing is known
    /// because a file cannot be read.
    pub cost_usd: Option<f64>,
    /// The part that is known.
    pub cost_known_usd: f64,
    /// The models without a price, by name and each one once.
    pub no_price: Vec<String>,
    /// How many of the requests do not say how many tokens they took. Nobody knows what those cost.
    pub no_tokens: usize,
}

/// A session: what `list` says of each one, and what `show` and `compare` say first.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Listed {
    /// Its id.
    pub session: String,
    /// The last folder of the path where it began.
    pub project: Option<String>,
    /// When somebody first worked.
    pub started: Utc,
    /// When the last one stopped.
    pub ended: Utc,
    /// From one to the other.
    pub elapsed_ms: Ms,
    /// When at least one agent worked.
    pub working_ms: Ms,
    /// The rest, when nobody did.
    pub waiting_ms: Ms,
    /// How many messages the person wrote.
    pub rounds: usize,
    /// How many agents there were, without the main one.
    pub agents: usize,
    /// The most that worked at once, the main one too.
    pub most_at_once: usize,
    /// How many times the model was asked.
    pub requests: usize,
    /// All that it read and wrote.
    pub tokens: Tokens,
    /// What that cost.
    #[serde(flatten)]
    pub cost: Cost,
    /// Lines that nobody can understand.
    pub broken_lines: u64,
    /// The files that cannot be read. JSON says how many.
    #[serde(rename = "unread_files", serialize_with = "how_many")]
    pub unread: Vec<Unread>,
}

impl Listed {
    /// Whether all that may have requests in it was read. If not, what it cost is at least what we say.
    pub fn all_read(&self) -> bool {
        all_read(&self.unread)
    }
}

fn all_read(but: &[Unread]) -> bool {
    !but.iter().any(|one| one.what.has_work())
}

fn how_many<S: Serializer>(some: &[Unread], to: S) -> Result<S::Ok, S::Error> {
    some.len().serialize(to)
}

/// A session from the inside: what `show` says.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Shown {
    /// The same as in a list.
    #[serde(flatten)]
    pub whole: Listed,
    /// From each message of the person to the next one.
    pub by_round: Vec<ByRound>,
    /// Each agent, the main one first.
    pub by_agent: Vec<ByAgent>,
    /// Each tool, the one that took longest first.
    pub by_tool: Vec<ByTool>,
    /// How many agents worked at once.
    pub at_once: AtOnce,
    /// Whom the end was waiting for: all the time that somebody worked, in order, without holes and with nothing twice.
    pub path: Vec<PathPiece>,
}

/// From a message of the person to the next one.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ByRound {
    /// The first one is 1.
    pub n: usize,
    /// When the person wrote.
    pub started: Utc,
    /// When they wrote again, or the end.
    pub ended: Utc,
    /// When at least one agent worked.
    pub working_ms: Ms,
    /// The rest.
    pub waiting_ms: Ms,
    /// How many times the model was asked.
    pub requests: usize,
    /// What that cost.
    #[serde(flatten)]
    pub cost: Cost,
}

/// What an agent did.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ByAgent {
    /// `main`, or its id.
    pub agent: String,
    /// The main one is 0, and the others go in the order in which they began. With `--no-names` it is all that says who.
    pub number: usize,
    /// What it was launched for.
    pub name: Option<String>,
    /// `main`, or its type.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// Who launched it: `main`, or an id.
    pub parent: Option<String>,
    /// Nobody waited for it. Nothing: that is not known.
    pub background: Option<bool>,
    /// How hard it was asked to think.
    pub effort: Option<String>,
    /// Who answered it, in the order in which each one first did.
    pub models: Vec<String>,
    /// When it first worked.
    pub started: Option<Utc>,
    /// When it last did.
    pub ended: Option<Utc>,
    /// How many times it began to work.
    pub stretches: usize,
    /// How long it worked, one stretch after another.
    pub working_ms: Ms,
    /// How much of it the end was waiting for.
    pub path_ms: Ms,
    /// How many times it asked the model.
    pub requests: usize,
    /// All that it read and wrote.
    pub tokens: Tokens,
    /// What that cost. All of it is not known if its file cannot be read, with prices or without.
    #[serde(flatten)]
    pub cost: Cost,
    /// Its file cannot be read, or not to its end, and the rest is what there is of it.
    pub unread: bool,
    /// How many times it called a tool.
    pub tools: usize,
    /// From when to when each stretch goes, for whoever draws it.
    #[serde(skip)]
    pub spans: Vec<Span>,
}

/// What a tool took.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ByTool {
    /// Its name.
    pub tool: String,
    /// How many times somebody called it.
    pub calls: usize,
    /// How many of them failed.
    pub failed: usize,
    /// How many have no result, and so no time.
    pub unfinished: usize,
    /// All the calls, one after another. Many run at once, so it adds up to nothing of the session.
    pub total_ms: Ms,
    /// The longest one.
    pub longest_ms: Ms,
}

/// How many agents worked at once, the main one too.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AtOnce {
    /// The most that there were.
    pub most: usize,
    /// For how long there were exactly so many. Together they are the whole session.
    pub ms: BTreeMap<usize, Ms>,
}

/// A piece of what the end was waiting for.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PathPiece {
    /// `main`, or an id.
    pub agent: String,
    /// When it begins.
    pub started: Utc,
    /// How long it is.
    pub ms: Ms,
}

/// How the money is added up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum By {
    /// By the day of each request, on the clock of this computer.
    Day,
    /// By project.
    Project,
    /// By the model that answered.
    Model,
    /// By type of agent. The one that you talk to is `main`.
    Agent,
}

/// A part of the money: what `cost` says of each group.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    /// How it was added up.
    pub by: By,
    /// Which day, project, model or type of agent. Nothing: that is not known.
    pub key: Option<String>,
    /// How many sessions have a request in it.
    pub sessions: usize,
    /// How many times the model was asked.
    pub requests: usize,
    /// All that it read and wrote.
    pub tokens: Tokens,
    /// What that cost.
    #[serde(flatten)]
    pub cost: Cost,
    /// The files of these sessions that cannot be read, and those of other sessions with an agent of this type or of this
    /// project. JSON says how many.
    #[serde(rename = "unread_files", serialize_with = "how_many")]
    pub unread: Vec<Unread>,
}

impl Group {
    /// Whether all that may have requests in these sessions was read. If not, what they cost is at least what we say.
    pub fn all_read(&self) -> bool {
        all_read(&self.unread)
    }
}

/// Two sessions, one beside the other.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Compared {
    /// The first one.
    pub a: Listed,
    /// The second one.
    pub b: Listed,
    /// The second one less the first one.
    pub difference: Difference,
}

/// The second session less the first one, for every number of [`Listed`].
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[allow(missing_docs, reason = "each one is what it is in `Listed`")]
pub struct Difference {
    pub elapsed_ms: i64,
    pub working_ms: i64,
    pub waiting_ms: i64,
    pub rounds: i64,
    pub agents: i64,
    pub most_at_once: i64,
    pub requests: i64,
    pub tokens: TokensDifference,
    /// Nothing, if that of one of the two is not known, or is only a part because a file cannot be read.
    pub cost_usd: Option<f64>,
    pub cost_known_usd: f64,
    pub no_tokens: i64,
    pub broken_lines: i64,
    pub unread_files: i64,
}

/// The tokens of the second session less those of the first one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[allow(missing_docs, reason = "each one is what it is in `Tokens`")]
pub struct TokensDifference {
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_write_5m: i64,
    pub cache_write_1h: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_written_in_utc_with_three_decimals() {
        for (at, written) in [
            (0, "1970-01-01T00:00:00.000Z"),
            (1_796_119_200_000, "2026-12-01T10:00:00.000Z"),
            (1_796_119_212_005, "2026-12-01T10:00:12.005Z"),
            (1_709_251_199_999, "2024-02-29T23:59:59.999Z"),
        ] {
            assert_eq!(Utc(at).to_string(), written);
            assert_eq!(serde_json::to_value(Utc(at)).unwrap(), written);
        }
        // What makes no sense does not stop anybody.
        assert!(Utc(u64::MAX).to_string().starts_with("9999-12-"));
    }
}
