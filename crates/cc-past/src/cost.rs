//! The money and the tokens of many sessions, added up.
//!
//! A session that goes on with another one begins with a copy of it. What is in both was paid once, so it counts in the
//! first of them and in no other, also when that one is not asked for: the parts always add up to the whole.

use crate::money::{Cost, Prices, Spent, Tokens};
use crate::session::Session;
use crate::when::Moment;
use jiff::tz::TimeZone;
use lab_trace::Span;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// What to put together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum By {
    /// Each day of this computer
    Day,
    /// The last folder of where each session began
    Project,
    /// The exact name of each model
    Model,
    /// The kind of agent, and `main` for the one that talks with the person
    Agent,
}

/// What a group of requests cost. The names are those of `--json`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    /// What was put together.
    pub by: By,
    /// What all of these have in common.
    pub key: String,
    /// In how many sessions they were.
    pub sessions: usize,
    /// How many requests to the model.
    pub requests: u64,
    /// Their tokens.
    pub tokens: Tokens,
    /// What they cost.
    #[serde(flatten)]
    pub cost: Cost,
}

/// All the groups, and the whole.
#[derive(Debug, Clone, PartialEq)]
pub struct Bill {
    /// The days in order, and of anything else what costs most first.
    pub groups: Vec<Group>,
    /// All of them together. A session can be in several groups, and here it counts once.
    pub whole: Group,
    /// Lines of these sessions that were broken. What they cost, if anything, is not here.
    pub broken_lines: u64,
}

/// What nobody says.
const UNKNOWN: &str = "unknown";

#[derive(Default)]
struct Sum {
    sessions: HashSet<usize>,
    spent: Spent,
}

/// Adds up the sessions in these places, and of them only what is in this time. All of them have to be here, with the
/// newest first, to know what is a copy.
pub fn bill(all: &[Session], chosen: &[usize], time: Option<Span>, by: By, prices: &Prices, zone: &TimeZone) -> Bill {
    let chosen: HashSet<usize> = chosen.iter().copied().collect();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut groups: HashMap<String, Sum> = HashMap::new();
    let mut whole = Sum::default();
    for (place, session) in all.iter().enumerate().rev() {
        for agent in &session.agents {
            for request in &agent.track.requests {
                if !seen.insert(&request.id) || !chosen.contains(&place) {
                    continue;
                }
                let at = request.at.or(session.bounds.map(|bounds| bounds.0));
                let inside = |(since, until)| at.is_some_and(|at| since <= at && at < until);
                if !time.is_none_or(inside) {
                    continue;
                }
                let model = &agent.track.models[request.model];
                let key = match by {
                    By::Day => at.map(|at| Moment(at).day(zone)),
                    By::Project => session.project.clone(),
                    By::Model => Some(model.clone()),
                    By::Agent => agent.kind.clone(),
                };
                for sum in [groups.entry(key.unwrap_or_else(|| UNKNOWN.to_owned())).or_default(), &mut whole] {
                    sum.sessions.insert(place);
                    sum.spent.add(model, request.tokens);
                }
            }
        }
    }
    let group = |(key, sum): (String, Sum)| Group {
        by,
        key,
        sessions: sum.sessions.len(),
        requests: sum.spent.requests(),
        tokens: sum.spent.tokens(),
        cost: prices.cost(&sum.spent),
    };
    let mut groups: Vec<Group> = groups.into_iter().map(group).collect();
    groups.sort_by(|a, b| {
        let dear = b.cost.cost_known_usd.total_cmp(&a.cost.cost_known_usd);
        let large = b.tokens.all().cmp(&a.tokens.all());
        let first = if by == By::Day { std::cmp::Ordering::Equal } else { dear.then(large) };
        first.then_with(|| a.key.cmp(&b.key))
    });
    let broken_lines = chosen.iter().map(|&place| all[place].broken()).sum();
    Bill { groups, broken_lines, whole: group(("all".to_owned(), whole)) }
}
