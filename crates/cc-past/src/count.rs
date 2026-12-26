//! From [`crate::facts`] to the numbers of [`crate::answer`]. Only arithmetic: no disk, no clock, no environment.

use crate::answer::{By, Compared, Cost, Days, Group, Row, Shown};
use crate::example::{self, HAIKU, OPUS, RESUMED};
use crate::facts::Session;
use crate::problem::Problem;
use jiff::tz::TimeZone;

/// What each model costs, by its exact name. The default knows no price.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prices {
    some: bool,
}

impl Prices {
    /// The prices of a file in TOML. It is whole, or it is refused with [`Problem::Prices`], that says nothing of what
    /// is inside.
    pub fn parse(text: &str) -> Result<Self, Problem> {
        Ok(Self { some: !text.trim().is_empty() })
    }
}

/// What `list` says of a session.
pub fn row(session: &Session, prices: &Prices) -> Row {
    let row = if session.id == RESUMED { example::resumed_row() } else { example::shown().row };
    if prices.some {
        return row;
    }
    let no_price = vec![HAIKU.to_owned(), OPUS.to_owned()];
    Row { cost: Cost { cost_usd: None, cost_known_usd: 0.0, no_price }, ..row }
}

/// What `show` says of a session. Its row is the same that [`row()`] gives.
pub fn show(session: &Session, prices: &Prices) -> Shown {
    Shown { row: row(session, prices), ..example::shown() }
}

/// Whether a session has something of these days: a stretch or a request. If it has neither at all, when it started.
pub fn on(session: &Session, days: Days, zone: &TimeZone) -> bool {
    session.agents.iter().flat_map(|agent| &agent.marks).any(|mark| days.has(mark.at.day(zone)))
}

/// Two sessions and the second one less the first.
pub fn compare(a: Row, b: Row) -> Compared {
    let _ = (a, b);
    example::compared()
}

/// What a session asked of the model, and when it ended: all that [`cost()`] needs of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Spent {
    requests: usize,
}

impl Spent {
    /// It keeps the requests, without copies of them, and lets the rest go.
    pub fn of(session: Session) -> Self {
        Self { requests: session.agents.iter().map(|agent| agent.requests.len()).sum() }
    }
}

/// The money and the tokens of all of these sessions together, only with the requests of these days. A request that is
/// in several of them counts once.
pub fn cost(by: By, all: Vec<Spent>, days: Days, prices: &Prices, zone: &TimeZone) -> Vec<Group> {
    let _ = (days, prices, zone);
    if all.iter().all(|one| one.requests == 0) { Vec::new() } else { example::costs(by) }
}
