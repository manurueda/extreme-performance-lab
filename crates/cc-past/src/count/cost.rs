//! Several sessions: which ones somebody asks for, and what they cost together.

use super::session::Session;
use super::time::date;
use super::used::Used;
use crate::Filter;
use crate::answer::{By, Cost};
use crate::prices::Prices;
use crate::read::transcript::Request;
use jiff::tz::TimeZone;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

impl Filter {
    /// Whether this moment is in the time that somebody asks for.
    fn has(&self, at: i64) -> bool {
        self.since.is_none_or(|since| since.as_millisecond() <= at)
            && self.until.is_none_or(|until| at < until.as_millisecond())
    }

    /// Whether the session is of the project, and somebody worked in it in that time.
    fn takes(&self, session: &Session) -> bool {
        let named = |wanted: &String| {
            session.project.as_ref().is_some_and(|name| name.to_lowercase().contains(&wanted.to_lowercase()))
        };
        let since = self.since.map_or(i64::MIN, |since| since.as_millisecond());
        let mut spans = session.agents.iter().flat_map(|agent| &agent.spans);
        self.project.as_ref().is_none_or(named)
            && spans.any(|span| self.has(span.from) || (span.from < since && since <= span.to && self.has(since)))
    }
}

/// The places of the sessions that the filter lets through, from the newest to the oldest.
pub fn choose(sessions: &[Session], filter: &Filter) -> Vec<usize> {
    let mut chosen: Vec<usize> = (0..sessions.len()).filter(|place| filter.takes(&sessions[*place])).collect();
    chosen.sort_by_key(|place| {
        let session = &sessions[*place];
        (Reverse(session.whole.from), Reverse(session.whole.to), &session.id)
    });
    chosen.truncate(filter.limit.unwrap_or(usize::MAX));
    chosen
}

/// The requests of a group.
#[derive(Default)]
struct Group {
    used: Used,
    sessions: u64,
    /// The last session that had one in it.
    last: Option<usize>,
}

/// What the chosen sessions cost. A request is of the session that ended first among all that have it, also if that one
/// is not chosen: so it is always in the same place, whoever asks.
pub fn cost(
    sessions: &[Session],
    chosen: &[usize],
    by: By,
    filter: &Filter,
    prices: &Prices,
    zone: &TimeZone,
) -> Vec<Cost> {
    let mut wanted = vec![false; sessions.len()];
    chosen.iter().for_each(|place| wanted[*place] = true);
    let mut order: Vec<usize> = (0..sessions.len()).collect();
    order.sort_by_key(|place| (sessions[*place].whole.to, &sessions[*place].id));

    let mut seen = HashSet::new();
    let mut groups: BTreeMap<Option<Arc<str>>, Group> = BTreeMap::new();
    for place in order {
        let session = &sessions[place];
        let project: Option<Arc<str>> = session.project.as_deref().map(Arc::from);
        for agent in &session.agents {
            let kind: Option<Arc<str>> = agent.kind.as_deref().map(Arc::from);
            for request in &agent.requests {
                if !seen.insert(request.key) || !wanted[place] || !filter.has(request.at) {
                    continue;
                }
                let key = match by {
                    By::Day => Some(day(request, zone)),
                    By::Project => project.clone(),
                    By::Model => request.model.clone(),
                    By::Agent => kind.clone(),
                };
                let group = groups.entry(key).or_default();
                group.used.add(request);
                if group.last.replace(place) != Some(place) {
                    group.sessions += 1;
                }
            }
        }
    }

    let one = |(key, group): (Option<Arc<str>>, Group)| Cost {
        by,
        key: key.as_deref().map(str::to_owned),
        sessions: group.sessions,
        requests: group.used.requests,
        tokens: group.used.tokens,
        money: group.used.money(prices),
    };
    let mut all: Vec<Cost> = groups.into_iter().map(one).collect();
    if by == By::Day {
        all.reverse();
    } else {
        // Without a price nobody knows who cost more, and then it is whoever used more.
        all.sort_by(|one, other| {
            let known = other.money.cost_known_usd.total_cmp(&one.money.cost_known_usd);
            let used = other.tokens.total().cmp(&one.tokens.total());
            one.key.is_none().cmp(&other.key.is_none()).then(known).then(used)
        });
    }
    all
}

/// The day of a request, where the computer is.
fn day(request: &Request, zone: &TimeZone) -> Arc<str> {
    zone.to_datetime(date(request.at)).date().to_string().into()
}
