//! The money and the tokens of several sessions together.

use super::prices::{Bill, Prices};
use super::stretch::{ends, first_known, stretches};
use crate::answer::{By, Days, Group};
use crate::facts::{Moment, Request, Session};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};

/// What a session asked of the model, and when it ended: all that [`cost()`] needs of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Spent {
    session: String,
    project: Option<String>,
    ended: Option<Moment>,
    /// The type of each agent, and what it asked.
    agents: Vec<(Option<String>, Vec<Request>)>,
}

impl Spent {
    /// It keeps the requests, without copies of them, and lets the rest go.
    pub fn of(session: Session) -> Self {
        let stretches: Vec<_> = session.agents.iter().flat_map(|agent| stretches(&agent.marks)).collect();
        let (_, ended) = ends(stretches.iter(), || first_known(&session.agents));
        let agents = session.agents.into_iter().filter(|agent| !agent.requests.is_empty());
        Self {
            session: session.id,
            project: session.project,
            ended,
            agents: agents.map(|agent| (agent.of_type().map(str::to_owned), agent.requests)).collect(),
        }
    }
}

/// What the requests of a group have in common.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Key<'a> {
    Day(Date),
    Name(&'a str),
    Unknown,
}

impl<'a> Key<'a> {
    fn of(name: Option<&'a str>) -> Self {
        name.map_or(Self::Unknown, Self::Name)
    }
}

#[derive(Default)]
struct Sum<'a> {
    bill: Bill<'a>,
    sessions: i64,
    /// The last session that had something here.
    last: Option<usize>,
}

/// The money and the tokens of all of these sessions together, only with the requests of these days. A request that is
/// in several of them counts once: for the one that ended before, because the others copied it.
pub fn cost(by: By, mut all: Vec<Spent>, days: Days, prices: &Prices, zone: &TimeZone) -> Vec<Group> {
    all.sort_by(|a, b| (a.ended, &a.session).cmp(&(b.ended, &b.session)));
    let mut seen: HashSet<&str> = HashSet::new();
    let mut groups: BTreeMap<Key, Sum> = BTreeMap::new();
    for (at, spent) in all.iter().enumerate() {
        for (kind, requests) in &spent.agents {
            for request in requests {
                let day = request.at.day(zone);
                if !days.has(day) || !seen.insert(&request.id) {
                    continue;
                }
                let key = match by {
                    By::Day => Key::Day(day),
                    By::Project => Key::of(spent.project.as_deref()),
                    By::Model => Key::Name(&request.model),
                    By::Agent => Key::of(kind.as_deref()),
                };
                let sum = groups.entry(key).or_default();
                sum.bill.add(request);
                if sum.last.replace(at) != Some(at) {
                    sum.sessions += 1;
                }
            }
        }
    }
    let group = |(key, sum): (Key, Sum)| Group {
        by,
        key: match key {
            Key::Day(day) => Some(day.to_string()),
            Key::Name(name) => Some(name.to_owned()),
            Key::Unknown => None,
        },
        sessions: sum.sessions,
        requests: sum.bill.requests(),
        tokens: sum.bill.tokens(),
        cost: sum.bill.cost(prices),
    };
    // Days from the newest one. The rest by money, by tokens and by name, that is how they already come.
    if by == By::Day {
        return groups.into_iter().rev().map(group).collect();
    }
    let mut groups: Vec<Group> = groups.into_iter().map(group).collect();
    groups.sort_by(|a, b| {
        let money = b.cost.cost_known_usd.total_cmp(&a.cost.cost_known_usd);
        money.then_with(|| Reverse(a.tokens.total()).cmp(&Reverse(b.tokens.total())))
    });
    groups
}
