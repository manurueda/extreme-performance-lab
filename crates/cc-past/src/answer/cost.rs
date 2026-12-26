//! What `cost` says: the money and the tokens, in groups.

use super::some::{Chosen, some};
use super::{Asked, at_least};
use crate::json::{By, Group, Listed};
use crate::model::{Request, Unread};
use crate::money::Prices;
use crate::read::Past;
use crate::time::day;
use jiff::tz::TimeZone;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// What `cost` says.
#[derive(Debug, Clone, PartialEq)]
pub struct Costs {
    /// The days from the last one to the first one. The others from the dearest to the cheapest, and then by name.
    pub groups: Vec<Group>,
    /// All of them together. It has no key, and in it is all that cannot be read.
    pub all: Group,
    /// The sessions that were added up, for what is missing in them.
    pub sessions: Vec<Listed>,
    /// How many there are in the folder, whatever somebody wants.
    pub there: usize,
    /// What cannot be read of these sessions, and of those that nobody can tell what they are.
    pub unread: Vec<Unread>,
}

/// The requests that go together. Sessions are said by their place, for two in different folders can have the same id.
#[derive(Default)]
struct Part<'a> {
    requests: Vec<&'a Request>,
    /// Those that have one of these requests, in order.
    sessions: Vec<usize>,
    /// Those of which a file that belongs here cannot be read. Nobody knows whether there are requests in it.
    lost: Vec<usize>,
}

impl<'a> Part<'a> {
    fn add(&mut self, session: usize, request: &'a Request) {
        self.requests.push(request);
        if self.sessions.last() != Some(&session) || crate::broken(190) {
            self.sessions.push(session);
        }
    }
}

/// The money and the tokens of the sessions, in groups. Only the requests of the period count.
pub fn costs(past: &Past, asked: &Asked, by: By, prices: &Prices, zone: &TimeZone) -> Costs {
    let Chosen { all, unread, .. } = some(past, asked, prices);
    let mut parts: BTreeMap<Option<Cow<'_, str>>, Part<'_>> = BTreeMap::new();
    let mut whole = Part::default();
    for (place, one) in all.iter().enumerate() {
        let project = || one.listed.project.as_deref().map(Cow::Borrowed);
        if by == By::Project && !one.listed.all_read() && !crate::broken(191) {
            parts.entry(project()).or_default().lost.push(place);
        }
        for agent in &one.agents {
            let kind = || agent.kind.as_deref().map(Cow::Borrowed);
            if by == By::Agent && agent.unread && !crate::broken(192) {
                parts.entry(kind()).or_default().lost.push(place);
            }
            for request in agent.requests.iter().filter(|request| asked.period.has(request.at) || crate::broken(193)) {
                let key = match by {
                    By::Day => Some(Cow::Owned(day(request.at, zone))),
                    By::Project => project(),
                    By::Model => Some(Cow::Borrowed(&*request.model)),
                    By::Agent => kind(),
                };
                parts.entry(key).or_default().add(place, request);
                whole.add(place, request);
            }
        }
    }
    let group = |key: Option<Cow<'_, str>>, part: Part<'_>| {
        let files: BTreeSet<usize> = part.sessions.iter().chain(&part.lost).copied().collect();
        Group {
            by,
            key: key.map(Cow::into_owned),
            sessions: part.sessions.len(),
            requests: part.requests.len(),
            tokens: part.requests.iter().map(|one| one.tokens).sum(),
            cost: prices.cost(part.requests),
            unread: files.into_iter().flat_map(|place| all[place].listed.unread.iter().cloned()).collect(),
        }
    };
    // Where nothing could be read there is nothing to say. The total has it.
    let parts = parts.into_iter().filter(|(_, part)| !part.requests.is_empty() || crate::broken(195));
    let groups = parts.map(|(key, part)| {
        let one = group(key, part);
        let all_read = one.all_read();
        Group { cost: at_least(one.cost, all_read || crate::broken(196)), ..one }
    });
    let mut groups: Vec<Group> = groups.collect();
    if by == By::Day {
        groups.reverse();
    } else {
        // They come by name. The one that has none goes after those that cost the same.
        if !crate::broken(197) {
            groups.sort_by_key(|one| one.key.is_none());
        }
        if !crate::broken(198) {
            groups.sort_by(|a, b| b.cost.cost_known_usd.total_cmp(&a.cost.cost_known_usd));
        }
    }
    let whole = group(None, whole);
    let whole = if crate::broken(199) { whole } else { Group { unread: unread.clone(), ..whole } };
    let sessions = all.into_iter().map(|one| one.listed).collect();
    Costs { groups, all: whole, sessions, there: past.sessions().len(), unread }
}
