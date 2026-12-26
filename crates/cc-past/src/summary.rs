//! What a whole session took and cost, and two of them next to each other.

use crate::money::{Cost, Prices, Tokens, tidy};
use crate::session::Session;
use crate::when::Moment;
use serde::Serialize;

/// A session in one line. The names are those of `--json`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    /// Its name.
    pub session: String,
    /// The last folder of where it began. Nothing if no line says it.
    pub project: Option<String>,
    /// When its first stretch began.
    pub started: Option<Moment>,
    /// When its last stretch ended.
    pub ended: Option<Moment>,
    /// From one to the other.
    pub elapsed_ms: u64,
    /// For how long at least one agent worked.
    pub working_ms: u64,
    /// The rest.
    pub waiting_ms: u64,
    /// How many messages of the person there are.
    pub rounds: u64,
    /// How many agents were launched. The main one is not counted.
    pub agents: u64,
    /// Requests to the model.
    pub requests: u64,
    /// Their tokens.
    pub tokens: Tokens,
    /// What they cost.
    #[serde(flatten)]
    pub cost: Cost,
    /// Lines that were not what they should.
    pub broken_lines: u64,
    /// Requests that came before any message, so nobody knows how long they took. They are in no time.
    pub untimed_requests: u64,
    /// Whether the times say anything. If all that there is are requests without one, they are zeros that nobody measured.
    #[serde(skip)]
    pub timed: bool,
}

impl Summary {
    /// Of this session, with these prices.
    pub fn of(session: &Session, prices: &Prices) -> Self {
        let spent = session.spent();
        let (elapsed_ms, working_ms) = (session.elapsed(), session.working());
        Self {
            session: session.id.clone(),
            project: session.project.clone(),
            started: session.bounds.map(|bounds| Moment(bounds.0)),
            ended: session.bounds.map(|bounds| Moment(bounds.1)),
            elapsed_ms,
            working_ms,
            waiting_ms: elapsed_ms.saturating_sub(working_ms),
            rounds: session.main().track.rounds.len() as u64,
            agents: session.agents.len() as u64 - 1,
            requests: spent.requests(),
            tokens: spent.tokens(),
            cost: prices.cost(&spent),
            broken_lines: session.broken(),
            untimed_requests: session.untimed() as u64,
            timed: session.worked() || session.untimed() == 0,
        }
    }
}

/// Two sessions, and what the second one has more than the first one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Comparison {
    /// The first one.
    pub a: Summary,
    /// The other one.
    pub b: Summary,
    /// Each number of `b` without that of `a`.
    pub difference: Difference,
}

/// What each number of a session has more than that of another one. It is less than nothing if it has less.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[allow(missing_docs, reason = "they are the numbers of a `Summary`")]
pub struct Difference {
    pub elapsed_ms: i64,
    pub working_ms: i64,
    pub waiting_ms: i64,
    pub rounds: i64,
    pub agents: i64,
    pub requests: i64,
    pub tokens: TokensMore,
    pub cost_usd: Option<f64>,
    pub cost_known_usd: f64,
    pub broken_lines: i64,
}

/// The same, for tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[allow(missing_docs, reason = "they are the numbers of `Tokens`")]
pub struct TokensMore {
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_write_5m: i64,
    pub cache_write_1h: i64,
}

impl Comparison {
    /// Puts them next to each other.
    pub fn of(a: Summary, b: Summary) -> Self {
        let more = |of: fn(&Summary) -> u64| of(&b).cast_signed().saturating_sub(of(&a).cast_signed());
        let difference = Difference {
            elapsed_ms: more(|one| one.elapsed_ms),
            working_ms: more(|one| one.working_ms),
            waiting_ms: more(|one| one.waiting_ms),
            rounds: more(|one| one.rounds),
            agents: more(|one| one.agents),
            requests: more(|one| one.requests),
            tokens: TokensMore {
                input: more(|one| one.tokens.input),
                output: more(|one| one.tokens.output),
                cache_read: more(|one| one.tokens.cache_read),
                cache_write_5m: more(|one| one.tokens.cache_write_5m),
                cache_write_1h: more(|one| one.tokens.cache_write_1h),
            },
            cost_usd: a.cost.cost_usd.zip(b.cost.cost_usd).map(|(a, b)| tidy(b - a)),
            cost_known_usd: tidy(b.cost.cost_known_usd - a.cost.cost_known_usd),
            broken_lines: more(|one| one.broken_lines),
        };
        Self { a, b, difference }
    }
}
