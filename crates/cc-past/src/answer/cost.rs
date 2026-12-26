//! What `cost` says: the money and the tokens, in groups.

use super::Asked;
use super::some::{some, together};
use crate::json::{By, Group, Listed};
use crate::model::{Request, Unread};
use crate::money::Prices;
use crate::read::Past;
use crate::time::day;
use jiff::tz::TimeZone;
use std::collections::BTreeMap;

/// What `cost` says.
#[derive(Debug, Clone, PartialEq)]
pub struct Costs {
    /// The days from the last one to the first one. The others from the dearest to the cheapest, and then by name.
    pub groups: Vec<Group>,
    /// All of them together, with each session once. It has no key, and in it is all that cannot be read.
    pub all: Group,
    /// The sessions that were added up, for what is missing in them.
    pub sessions: Vec<Listed>,
    /// How many there are in the folder, whatever somebody wants.
    pub there: usize,
    /// What cannot be read of these sessions, and of those that nobody can tell what they are.
    pub unread: Vec<Unread>,
}

/// The money and the tokens of the sessions, in groups. Only the requests of the period count.
pub fn costs(past: &Past, asked: &Asked, by: By, prices: &Prices, zone: &TimeZone) -> Costs {
    let (all, _, unread) = some(past, asked, prices);
    let requests = together(&all, &asked.period);
    let mut groups: BTreeMap<Option<String>, Vec<(&Listed, &Request)>> = BTreeMap::new();
    for (session, kind, request) in &requests {
        let key = match by {
            By::Day => Some(day(request.at, zone)),
            By::Project => session.project.clone(),
            By::Model => Some(request.model.to_string()),
            By::Agent => kind.map(str::to_owned),
        };
        groups.entry(key).or_default().push((session, request));
    }
    let group = |key, some: &[(&Listed, &Request)]| {
        let sessions: BTreeMap<&str, &Listed> = some.iter().map(|(one, _)| (one.session.as_str(), *one)).collect();
        Group {
            by,
            key,
            sessions: sessions.len(),
            requests: some.len(),
            tokens: some.iter().map(|(_, request)| request.tokens).sum(),
            cost: prices.cost(some.iter().map(|(_, request)| *request)),
            unread: sessions.values().flat_map(|one| one.unread.clone()).collect(),
        }
    };
    let whole: Vec<(&Listed, &Request)> = requests.iter().map(|(session, _, request)| (*session, *request)).collect();
    let whole = Group { sessions: all.len(), unread: unread.clone(), ..group(None, &whole) };
    let mut groups: Vec<Group> = groups.into_iter().map(|(key, some)| group(key, &some)).collect();
    if by == By::Day {
        groups.reverse();
    }
    let sessions = all.into_iter().map(|one| one.listed).collect();
    Costs { groups, all: whole, sessions, there: past.sessions().len(), unread }
}
