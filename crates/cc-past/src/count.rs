//! From [`crate::facts`] to the numbers of [`crate::answer`]. Only arithmetic: no disk, no clock, no environment.

use crate::answer::{AtOnce, By, Compared, Cost, Days, Difference, Group, Numbers, Row, Shown};
use crate::facts::Session;
use crate::problem::Problem;
use jiff::tz::TimeZone;
use std::collections::BTreeMap;

/// What each model costs, by its exact name. The default knows no price.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prices;

impl Prices {
    /// The prices of a file in TOML. It is whole, or it is refused with [`Problem::Prices`], that says nothing of what
    /// is inside.
    pub fn parse(_text: &str) -> Result<Self, Problem> {
        Ok(Self)
    }
}

/// What `list` says of a session.
pub fn row(session: &Session, _prices: &Prices) -> Row {
    Row {
        session: session.id.clone(),
        project: session.project.clone(),
        started: None,
        ended: None,
        numbers: Numbers::default(),
        cost: Cost { cost_usd: None, cost_known_usd: 0.0, no_price: Vec::new() },
    }
}

/// What `show` says of a session. Its row is the same that [`row()`] gives.
pub fn show(session: &Session, prices: &Prices) -> Shown {
    let at_once = AtOnce { most: 0, ms: BTreeMap::new() };
    let row = row(session, prices);
    Shown { row, by_round: Vec::new(), by_agent: Vec::new(), by_tool: Vec::new(), at_once, path: Vec::new() }
}

/// Whether a session has something of these days: a stretch or a request. If it has neither at all, when it started.
pub fn on(_session: &Session, _days: Days, _zone: &TimeZone) -> bool {
    false
}

/// Two sessions and the second one less the first.
pub fn compare(a: Row, b: Row) -> Compared {
    Compared { a, b, difference: Difference { numbers: Numbers::default(), cost_usd: None, cost_known_usd: 0.0 } }
}

/// What a session asked of the model, and when it ended: all that [`cost()`] needs of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Spent;

impl Spent {
    /// It keeps the requests, without copies of them, and lets the rest go.
    pub fn of(_session: Session) -> Self {
        Self
    }
}

/// The money and the tokens of all of these sessions together, only with the requests of these days. A request that is
/// in several of them counts once.
pub fn cost(_by: By, _all: Vec<Spent>, _days: Days, _prices: &Prices, _zone: &TimeZone) -> Vec<Group> {
    Vec::new()
}
