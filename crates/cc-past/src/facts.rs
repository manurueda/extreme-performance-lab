//! What a session did, without anything that was said in it.
//!
//! Numbers are whole and have a sign, because `compare` subtracts them. Whoever reads cuts what is beyond any sense, so
//! no sum of these overflows.

use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use serde::{Serialize, Serializer};
use std::collections::HashMap;
use std::fmt;
use std::iter::Sum;
use std::ops::{AddAssign, Sub};
use std::sync::Arc;

/// What the main agent is called wherever an agent is named.
pub const MAIN: &str = "main";

/// What a model or a tool is called if what is there does not look like a name.
pub const STRANGE: &str = "?";

/// A moment, in milliseconds since 1970 by UTC. In JSON, `2026-12-01T10:00:00.000Z`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Moment(pub i64);

impl Moment {
    /// The moment that a line says. Nothing if it is not one.
    pub fn parse(text: &str) -> Option<Self> {
        text.parse::<Timestamp>().ok().map(|moment| Self(moment.as_millisecond()))
    }

    /// What a clock on the wall of this zone showed.
    pub fn there(self, zone: &TimeZone) -> DateTime {
        zone.to_datetime(self.timestamp())
    }

    /// The day in this zone.
    pub fn day(self, zone: &TimeZone) -> Date {
        self.there(zone).date()
    }

    /// Only a number that is no date fails, and [`Moment::parse`] gives none.
    pub(crate) fn timestamp(self) -> Timestamp {
        Timestamp::from_millisecond(self.0).unwrap_or_default()
    }
}

impl fmt::Display for Moment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.3}", self.timestamp())
    }
}

impl Serialize for Moment {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// From one moment until another, which is never before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Span {
    start: Moment,
    end: Moment,
}

impl Span {
    /// Between these two. If the clock went back between them, it takes no time.
    pub fn new(start: Moment, end: Moment) -> Self {
        Self { start, end: end.max(start) }
    }

    /// When it starts.
    pub fn start(self) -> Moment {
        self.start
    }

    /// When it ends.
    pub fn end(self) -> Moment {
        self.end
    }

    /// How long it is, in milliseconds.
    pub fn ms(self) -> i64 {
        self.end.0 - self.start.0
    }
}

/// The same time with nothing twice, by the clock. Those that touch are one, and what takes no time is not there.
pub fn union(mut spans: Vec<Span>) -> Vec<Span> {
    spans.retain(|span| span.ms() > 0);
    spans.sort_unstable();
    let mut all: Vec<Span> = Vec::with_capacity(spans.len());
    for span in spans {
        match all.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            _ => all.push(span),
        }
    }
    all
}

/// Tokens, by what they cost.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Tokens {
    /// Read by the model, and not from the cache.
    pub input: i64,
    /// Written by the model.
    pub output: i64,
    /// Read from the cache.
    pub cache_read: i64,
    /// Written to the cache for 5 minutes.
    pub cache_write_5m: i64,
    /// Written to the cache for an hour.
    pub cache_write_1h: i64,
}

impl Tokens {
    /// All of them together.
    pub fn total(self) -> i64 {
        self.input + self.output + self.cache_read + self.cache_write_5m + self.cache_write_1h
    }
}

impl AddAssign for Tokens {
    fn add_assign(&mut self, other: Self) {
        self.input += other.input;
        self.output += other.output;
        self.cache_read += other.cache_read;
        self.cache_write_5m += other.cache_write_5m;
        self.cache_write_1h += other.cache_write_1h;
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

impl Sub for Tokens {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self {
            input: self.input - other.input,
            output: self.output - other.output,
            cache_read: self.cache_read - other.cache_read,
            cache_write_5m: self.cache_write_5m - other.cache_write_5m,
            cache_write_1h: self.cache_write_1h - other.cache_write_1h,
        }
    }
}

/// Something that was asked of the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The `message.id`, or a print of one that does not look like an id. A session that goes on from another one has a
    /// copy of its lines, with the same ids.
    pub id: String,
    /// When its first line was written.
    pub at: Moment,
    /// The exact name of the model, or [`STRANGE`].
    pub model: Arc<str>,
    /// What its last line says.
    pub tokens: Tokens,
}

/// A line of an agent that says when it worked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    /// When it was written.
    pub at: Moment,
    /// What it is.
    pub what: What,
}

/// What a line is for whoever counts the time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// A message for this agent. A stretch starts here if something comes of it.
    Message {
        /// Whether a person wrote it in the main one, and then a round starts too.
        person: bool,
    },
    /// The agent wrote: a line `assistant`.
    Wrote,
    /// A tool answered to it: a line with a `tool_result`.
    Answered,
}

/// One use of a tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// The id of the `tool_use`, or a print of one that does not look like an id.
    pub id: String,
    /// The name of the tool, or `?` if what is there does not look like a name.
    pub tool: Arc<str>,
    /// When it was asked for.
    pub at: Moment,
    /// When its first result came. Nothing: it did not end.
    pub ended: Option<Moment>,
    /// Whether that result says that it failed.
    pub failed: bool,
}

impl Call {
    /// From when it was asked for until its result. Nothing if it did not end.
    pub fn span(&self) -> Option<Span> {
        self.ended.map(|ended| Span::new(self.at, ended))
    }
}

/// Who launched an agent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Parent {
    /// Nobody, because it is the main one. Or nobody knows, because the file that says it is not there.
    #[default]
    Nobody,
    /// The main one.
    Main,
    /// Another one, by its id. It can be one that has no file.
    Agent(String),
}

impl Parent {
    /// What it is called in an answer. Nothing if nobody knows.
    pub fn called(&self) -> Option<&str> {
        match self {
            Self::Nobody => None,
            Self::Main => Some(MAIN),
            Self::Agent(id) => Some(id),
        }
    }
}

/// Below whom each agent goes, as places in this list. Each one comes with its id and the one of whoever launched it.
///
/// The first is the main one, and goes below itself. Nobody is lost: whoever does not say who launched it goes below the
/// main one, and so does whoever says somebody that is not here, or goes up in a circle and never gets to the main one.
pub fn above<'a>(agents: impl IntoIterator<Item = (&'a str, Option<&'a str>)>) -> Vec<usize> {
    let agents: Vec<_> = agents.into_iter().collect();
    let places: HashMap<&str, usize> = agents.iter().enumerate().skip(1).map(|(at, &(id, _))| (id, at)).collect();
    let said = |parent: Option<&str>| parent.and_then(|id| places.get(id)).copied().unwrap_or(0);
    let mut above: Vec<usize> = agents.iter().map(|&(_, parent)| said(parent)).collect();
    // Whether each one gets to the main one. Until somebody knows it, no: whoever comes back here goes in a circle.
    let mut gets: Vec<Option<bool>> = vec![None; above.len()];
    gets.iter_mut().take(1).for_each(|main| *main = Some(true));
    for start in 0..above.len() {
        let (mut at, mut way) = (start, Vec::new());
        while gets[at].is_none() {
            gets[at] = Some(false);
            way.push(at);
            at = above[at];
        }
        let known = gets[at];
        way.into_iter().for_each(|at| gets[at] = known);
    }
    above.iter_mut().zip(gets).filter(|(_, gets)| *gets != Some(true)).for_each(|(above, _)| *above = 0);
    above
}

/// One agent, and the main one is one more. The default is a main one that has done nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Agent {
    /// Its id. Nothing: it is the main one.
    pub id: Option<String>,
    /// What whoever launched it called it.
    pub name: Option<String>,
    /// Which type of agent it is, such as `Explore`.
    pub kind: Option<String>,
    /// Who launched it.
    pub parent: Parent,
    /// The id of the call that launched it.
    pub launched_by: Option<String>,
    /// How hard the model was asked to think.
    pub effort: Option<String>,
    /// Its messages, what it wrote and what it got back, in the order of its file. The clock can go back in it.
    pub marks: Vec<Mark>,
    /// What it asked of the model, in the order of their first lines.
    pub requests: Vec<Request>,
    /// The tools that it used, in the order in which it asked for them. Each id is there once.
    pub calls: Vec<Call>,
}

impl Agent {
    /// What it is called in an answer: [`MAIN`], or its id.
    pub fn called(&self) -> &str {
        self.id.as_deref().unwrap_or(MAIN)
    }

    /// Its type in an answer: [`MAIN`] for the main one. Nothing if nobody knows.
    pub fn of_type(&self) -> Option<&str> {
        if self.id.is_none() { Some(MAIN) } else { self.kind.as_deref() }
    }
}

/// A session: what all of its agents did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// Its id, which is the name of its file.
    pub id: String,
    /// The last folder of the place where it began. Nothing if no line says it.
    pub project: Option<String>,
    /// The main one is always there, and is the first. The others go by the time of their first mark, and then by their
    /// id. A request is only in one of them: the first that has it.
    pub agents: Vec<Agent>,
    /// How many lines of all of its files are broken.
    pub broken_lines: i64,
    /// How many of its files and folders could not be read. What they have is missing here.
    pub unread_files: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_that_overlaps_is_there_once() {
        let span = |from, to| Span::new(Moment(from), Moment(to));
        let all = union(vec![span(50, 60), span(0, 10), span(5, 8), span(10, 20), span(30, 30), span(55, 70)]);
        assert_eq!(all, [span(0, 20), span(50, 70)]);
    }

    #[test]
    fn whoever_is_lost_goes_below_the_main_one() {
        let agents = [
            ("main", None),
            ("child", Some("main")),
            ("grandchild", Some("child")),
            ("nobody", None),
            ("gone", Some("somebody")),
            ("itself", Some("itself")),
            ("round", Some("and round")),
            ("and round", Some("round")),
            ("below them", Some("round")),
        ];
        assert_eq!(above(agents), [0, 0, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(above([]), Vec::<usize>::new());
    }
}
