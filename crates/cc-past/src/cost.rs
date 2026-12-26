//! The money and the tokens of many sessions, added up.
//!
//! A session that goes on with another one begins with a copy of it. What is in both was paid once, so it counts in the
//! first of them that is asked for, and in no other.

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
    /// What all of these have in common. Nothing if nobody says it.
    pub key: Option<String>,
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
    /// All of them together, without a key. A session can be in several groups, and here it counts once.
    pub whole: Group,
    /// How many files of agents of these sessions are not there or could not be read.
    pub unread: u64,
    /// In how many of these sessions what had been said was summed up.
    pub summed_up: usize,
}

#[derive(Default)]
struct Sum {
    sessions: HashSet<usize>,
    spent: Spent,
}

/// Adds up the sessions in these places, and of them only what is in this time. The newest are the first.
pub fn bill(all: &[Session], chosen: &[usize], time: Option<Span>, by: By, prices: &Prices, zone: &TimeZone) -> Bill {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut groups: HashMap<Option<String>, Sum> = HashMap::new();
    let mut whole = Sum::default();
    for &place in chosen.iter().rev() {
        let session = &all[place];
        for agent in &session.agents {
            for request in &agent.track.requests {
                if !seen.insert(&request.id) {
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
                for sum in [groups.entry(key).or_default(), &mut whole] {
                    sum.sessions.insert(place);
                    sum.spent.add(model, request.tokens);
                }
            }
        }
    }
    let chosen = || chosen.iter().map(|&place| (place, &all[place]));
    let missing: Vec<_> = chosen().filter(|(_, session)| session.unread() > 0).collect();
    let group = |(key, sum): (Option<String>, Sum), complete: bool| Group {
        by,
        key,
        sessions: sum.sessions.len(),
        requests: sum.spent.requests(),
        tokens: sum.spent.tokens(),
        cost: prices.cost(&sum.spent).of_all(complete),
    };
    // What cannot be read is of a project and of a type of agent that are known. Of which day and of which model it is nobody
    // knows, so it can be of any where its session is.
    let lacks = |key: &Option<String>, sum: &Sum| {
        missing.iter().any(|(place, session)| match by {
            By::Project => session.project == *key,
            By::Agent => session.agents.iter().any(|agent| agent.unread && agent.kind == *key),
            By::Day | By::Model => sum.sessions.contains(place),
        })
    };
    let mut groups: Vec<Group> = groups
        .into_iter()
        .map(|one| {
            let complete = !lacks(&one.0, &one.1);
            group(one, complete)
        })
        .collect();
    groups.sort_by(|a, b| {
        let dear = b.cost.cost_known_usd.total_cmp(&a.cost.cost_known_usd);
        let large = b.tokens.all().cmp(&a.tokens.all());
        let first = if by == By::Day { std::cmp::Ordering::Equal } else { dear.then(large) };
        first.then_with(|| a.key.cmp(&b.key))
    });
    Bill {
        groups,
        whole: group((None, whole), missing.is_empty()),
        unread: missing.iter().map(|(_, session)| session.unread() as u64).sum(),
        summed_up: chosen().filter(|(_, session)| session.summaries() > 0).count(),
    }
}
