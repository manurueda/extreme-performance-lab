//! What the library answers, which is exactly what `--json` prints.
//!
//! Lengths are whole milliseconds and dates are in UTC, always with three decimals. What is not known is `null`.

use jiff::Timestamp;
use lab_core::say;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The tokens of some requests, by what they cost.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Tokens {
    /// What went in and was not in the cache.
    pub input: u64,
    /// What the model wrote.
    pub output: u64,
    /// What was read from the cache.
    pub cache_read: u64,
    /// What was put in the cache for five minutes.
    pub cache_write_5m: u64,
    /// What was put in the cache for an hour.
    pub cache_write_1h: u64,
}

impl Tokens {
    /// Adds others to these.
    pub fn add(&mut self, others: &Self) {
        self.input = self.input.saturating_add(others.input);
        self.output = self.output.saturating_add(others.output);
        self.cache_read = self.cache_read.saturating_add(others.cache_read);
        self.cache_write_5m = self.cache_write_5m.saturating_add(others.cache_write_5m);
        self.cache_write_1h = self.cache_write_1h.saturating_add(others.cache_write_1h);
    }

    /// How many there are of all kinds.
    pub fn total(&self) -> u64 {
        [self.output, self.cache_read, self.cache_write_5m, self.cache_write_1h]
            .into_iter()
            .fold(self.input, u64::saturating_add)
    }
}

/// What something cost.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Money {
    /// All of it in dollars, or nothing if a part is not known.
    pub cost_usd: Option<f64>,
    /// The part that is known.
    pub cost_known_usd: f64,
    /// The models without a price, in order. If the cost is not known and there is none here, some request did not say
    /// its model.
    pub no_price: Vec<String>,
}

impl Money {
    /// What it cost, in words: all of it, the part that is known, or that nobody knows. Never a zero for what is not known.
    pub fn said(&self) -> String {
        match self.cost_usd {
            Some(all) => say::usd(all),
            None if self.cost_known_usd > 0.0 => format!("at least {}", say::usd(self.cost_known_usd)),
            None => say::UNKNOWN.to_owned(),
        }
    }
}

/// A session, from the outside.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    /// Its id.
    pub session: String,
    /// The last folder of the place where it worked.
    pub project: Option<String>,
    /// When somebody began to work.
    #[serde(serialize_with = "date::one")]
    pub started: Timestamp,
    /// When the last one ended.
    #[serde(serialize_with = "date::one")]
    pub ended: Timestamp,
    /// From one to the other.
    pub elapsed_ms: u64,
    /// The part of it in which at least one agent worked.
    pub working_ms: u64,
    /// The rest: it waited for a person.
    pub waiting_ms: u64,
    /// How many times a person wrote.
    pub rounds: u64,
    /// How many subagents there were.
    pub agents: u64,
    /// How many times a model was asked.
    pub requests: u64,
    /// The tokens of all of them.
    pub tokens: Tokens,
    /// What they cost.
    #[serde(flatten)]
    pub money: Money,
    /// Lines that nobody could understand.
    pub broken_lines: u64,
    /// Files that nobody could read.
    pub unread_files: u64,
}

/// A session, from the inside.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Show {
    /// The same as in a list.
    #[serde(flatten)]
    pub summary: Summary,
    /// What happened after each message of the person.
    pub by_round: Vec<Round>,
    /// The main agent, and then the others by when they began.
    pub by_agent: Vec<Agent>,
    /// The tools, from the one that took the most time.
    pub by_tool: Vec<Tool>,
    /// How many worked at the same time.
    pub at_once: AtOnce,
    /// For whom the end was waiting at each moment in which somebody worked, in order.
    pub path: Vec<Piece>,
}

/// From a message of a person to the next one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Round {
    /// Which one it is. The first one is 1.
    pub n: u64,
    /// When the person wrote.
    #[serde(serialize_with = "date::one")]
    pub started: Timestamp,
    /// When the person wrote again, or when the session ended.
    #[serde(serialize_with = "date::one")]
    pub ended: Timestamp,
    /// How much of it somebody worked.
    pub working_ms: u64,
    /// The requests that began in it, of all agents.
    pub requests: u64,
    /// What they cost.
    #[serde(flatten)]
    pub money: Money,
}

/// What one agent did.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Agent {
    /// Its id, or `main`.
    pub agent: String,
    /// What it was for, in a few words.
    pub name: Option<String>,
    /// Its type. That of the main agent is `main`.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// Who launched it: `main` or an id. Nothing if nobody knows, or if it is the main agent.
    pub parent: Option<String>,
    /// The effort with which it was asked to think.
    pub effort: Option<String>,
    /// Its models, in the order in which it used them.
    pub models: Vec<String>,
    /// When it began to work, if it ever did.
    #[serde(serialize_with = "date::maybe")]
    pub started: Option<Timestamp>,
    /// When it stopped for the last time.
    #[serde(serialize_with = "date::maybe")]
    pub ended: Option<Timestamp>,
    /// How many times it began.
    pub stretches: u64,
    /// The sum of its stretches.
    pub working_ms: u64,
    /// How many times it asked a model.
    pub requests: u64,
    /// The tokens of its requests.
    pub tokens: Tokens,
    /// What they cost.
    #[serde(flatten)]
    pub money: Money,
    /// How many times it used a tool.
    pub tools: u64,
    /// Its stretches, by when they began.
    pub spans: Vec<Span>,
}

/// A stretch of work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Span {
    /// When the message came for which it worked.
    #[serde(serialize_with = "date::one")]
    pub started: Timestamp,
    /// The last thing that it did for it.
    #[serde(serialize_with = "date::one")]
    pub ended: Timestamp,
}

/// All the calls of a tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tool {
    /// Its name.
    pub tool: String,
    /// How many times it was used.
    pub calls: u64,
    /// How many of them failed.
    pub failed: u64,
    /// How many of them have no result, and so no time.
    pub unfinished: u64,
    /// The time of all the others, one after another, also if they ran at once.
    pub total_ms: u64,
    /// The time of the longest one.
    pub longest_ms: u64,
}

/// How many agents worked at the same time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AtOnce {
    /// The most that there were.
    pub most: u64,
    /// For how long exactly so many worked, from none to the most.
    pub ms: BTreeMap<u64, u64>,
}

/// A part of the time in which the end was waiting for this agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Piece {
    /// Its id, or `main`.
    pub agent: String,
    /// When it begins.
    #[serde(serialize_with = "date::one")]
    pub started: Timestamp,
    /// How long it is.
    pub ms: u64,
}

/// By what the money is added up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    /// By the day of each request, where the computer is.
    Day,
    /// By the last folder of the place of work.
    Project,
    /// By the name of the model.
    Model,
    /// By the type of the agent. The main one is `main`.
    Agent,
}

/// What a group cost.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cost {
    /// What the group is.
    pub by: By,
    /// Which one it is, or nothing if nobody knows.
    pub key: Option<String>,
    /// How many sessions have a request in it.
    pub sessions: u64,
    /// How many requests there are in it, each one once.
    pub requests: u64,
    /// Their tokens.
    pub tokens: Tokens,
    /// What they cost.
    #[serde(flatten)]
    pub money: Money,
}

/// Two sessions, next to each other.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Comparison {
    /// The first one.
    pub a: Summary,
    /// The second one.
    pub b: Summary,
    /// How much more the second one has of everything.
    pub difference: Difference,
}

/// What the second session has and the first one has not. With a minus, it is the first one that has more.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[allow(missing_docs, reason = "they are the numbers of a `Summary`, with the same names")]
pub struct Difference {
    pub elapsed_ms: i64,
    pub working_ms: i64,
    pub waiting_ms: i64,
    pub rounds: i64,
    pub agents: i64,
    pub requests: i64,
    pub tokens: TokensDifference,
    /// Nothing if one of both costs is not known.
    pub cost_usd: Option<f64>,
    pub cost_known_usd: f64,
    pub broken_lines: i64,
    pub unread_files: i64,
}

/// The same for each kind of [`Tokens`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[allow(missing_docs, reason = "they are the numbers of `Tokens`, with the same names")]
pub struct TokensDifference {
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_write_5m: i64,
    pub cache_write_1h: i64,
}

impl Comparison {
    /// Puts two sessions next to each other.
    pub fn of(a: Summary, b: Summary) -> Self {
        let tokens = TokensDifference {
            input: more(a.tokens.input, b.tokens.input),
            output: more(a.tokens.output, b.tokens.output),
            cache_read: more(a.tokens.cache_read, b.tokens.cache_read),
            cache_write_5m: more(a.tokens.cache_write_5m, b.tokens.cache_write_5m),
            cache_write_1h: more(a.tokens.cache_write_1h, b.tokens.cache_write_1h),
        };
        let difference = Difference {
            elapsed_ms: more(a.elapsed_ms, b.elapsed_ms),
            working_ms: more(a.working_ms, b.working_ms),
            waiting_ms: more(a.waiting_ms, b.waiting_ms),
            rounds: more(a.rounds, b.rounds),
            agents: more(a.agents, b.agents),
            requests: more(a.requests, b.requests),
            tokens,
            cost_usd: b.money.cost_usd.zip(a.money.cost_usd).map(|(b, a)| b - a),
            cost_known_usd: b.money.cost_known_usd - a.money.cost_known_usd,
            broken_lines: more(a.broken_lines, b.broken_lines),
            unread_files: more(a.unread_files, b.unread_files),
        };
        Self { a, b, difference }
    }
}

/// `b - a`, as far as a number with a sign goes.
fn more(a: u64, b: u64) -> i64 {
    let size = i64::try_from(a.abs_diff(b)).unwrap_or(i64::MAX);
    if b < a { -size } else { size }
}

/// Dates with their three decimals, also when they are zeros.
mod date {
    use jiff::Timestamp;
    use jiff::fmt::temporal::DateTimePrinter;
    use serde::Serializer;

    const PRINTER: DateTimePrinter = DateTimePrinter::new().precision(Some(3));

    pub fn one<S: Serializer>(at: &Timestamp, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&PRINTER.timestamp_to_string(at))
    }

    pub fn maybe<S: Serializer>(at: &Option<Timestamp>, to: S) -> Result<S::Ok, S::Error> {
        match at {
            Some(at) => one(at, to),
            None => to.serialize_none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cost_is_said_as_far_as_anybody_knows_it_and_never_as_a_zero() {
        for (cost_usd, cost_known_usd, said) in [
            (Some(1.2), 1.2, "$1.20"),
            // Nothing was asked, and that costs nothing.
            (Some(0.0), 0.0, "$0.00"),
            (None, 1.2, "at least $1.20"),
            (None, 0.0, "unknown"),
        ] {
            assert_eq!(Money { cost_usd, cost_known_usd, no_price: Vec::new() }.said(), said);
        }
    }

    #[test]
    fn a_difference_has_a_sign_and_does_not_overflow() {
        assert_eq!((more(5, 3), more(3, 5), more(3, 3)), (-2, 2, 0));
        assert_eq!((more(0, u64::MAX), more(u64::MAX, 0)), (i64::MAX, -i64::MAX));
    }

    #[test]
    fn a_date_always_has_three_decimals() {
        let span = |from: &str, to: &str| Span { started: from.parse().unwrap(), ended: to.parse().unwrap() };
        assert_eq!(
            serde_json::to_string(&span("2026-12-01T10:00:00Z", "2026-12-01T11:00:00.0409+01:00")).unwrap(),
            r#"{"started":"2026-12-01T10:00:00.000Z","ended":"2026-12-01T10:00:00.040Z"}"#
        );
    }
}
