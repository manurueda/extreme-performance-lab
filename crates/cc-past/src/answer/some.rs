//! Which sessions somebody wants, read and ready to be added up: what `list` and `cost` have in common.

use super::{Asked, listed};
use crate::json::Listed;
use crate::model::{Request, Unread};
use crate::money::{Prices, once};
use crate::read::{Found, Past};
use crate::time::{Period, Span, times};
use std::collections::HashSet;

/// A session of a list, with what it takes to add it to others.
pub(super) struct One {
    pub(super) listed: Listed,
    pub(super) spans: Vec<Span>,
    /// Each one once, with the type of the agent that made it.
    pub(super) requests: Vec<(Option<String>, Request)>,
}

/// The sessions that somebody wants, the newest one first, how many are older than those, and what cannot be read.
pub(super) fn some(past: &Past, asked: &Asked, prices: &Prices) -> (Vec<One>, usize, Vec<Unread>) {
    let some: Vec<&Found> = past.sessions().iter().collect();
    let read = past.each(&some, |session| {
        let Some((listed, times)) = listed(&session, prices).zip(times(&session)) else {
            return (None, session.unread);
        };
        if !asked.period.touches(&times) {
            return (None, Vec::new());
        }
        match (&asked.project, &listed.project) {
            (Some(_), None) => return (None, session.unread),
            (Some(part), Some(name)) if !name.to_lowercase().contains(&part.to_lowercase()) => {
                return (None, Vec::new());
            }
            _ => {}
        }
        let requests = once(&session).into_iter();
        let requests = requests.map(|(agent, one)| (session.agents[agent].kind.clone(), one.clone())).collect();
        (Some(One { listed, spans: times.work.spans().to_vec(), requests }), Vec::new())
    });
    let (mut all, mut unread) = (Vec::new(), Vec::new());
    for (one, files) in read {
        all.extend(one);
        unread.extend(files);
    }
    all.sort_by(|a: &One, b: &One| {
        let newest = (b.listed.started, b.listed.ended).cmp(&(a.listed.started, a.listed.ended));
        newest.then_with(|| a.listed.session.cmp(&b.listed.session))
    });
    let older = asked.limit.map_or(0, |limit| all.len().saturating_sub(limit));
    all.truncate(all.len() - older);
    unread.extend(all.iter().flat_map(|one| one.listed.unread.clone()));
    (all, older, unread)
}

/// The requests of several sessions in a period, each one once, with its session and the type of its agent. It is of the
/// session that ended first, because a copy goes on after.
pub(super) fn together<'a>(some: &'a [One], period: &Period) -> Vec<(&'a Listed, Option<&'a str>, &'a Request)> {
    let mut some: Vec<&One> = some.iter().collect();
    some.sort_by(|a, b| (a.listed.ended, &a.listed.session).cmp(&(b.listed.ended, &b.listed.session)));
    let (mut seen, mut all) = (HashSet::new(), Vec::new());
    for one in some {
        for (kind, request) in &one.requests {
            if seen.insert(&request.id) && period.has(request.at) {
                all.push((&one.listed, kind.as_deref(), request));
            }
        }
    }
    all
}
