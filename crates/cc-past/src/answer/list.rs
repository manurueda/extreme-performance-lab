//! What `list` says: a line for each session, and all of them together.

use super::some::{Chosen, some};
use super::{Asked, at_least};
use crate::json::{Cost, Listed, Utc};
use crate::model::{Ms, Request, Session, Unread};
use crate::money::{Prices, once};
use crate::read::Past;
use crate::time::{Times, Work, at_once, times};

/// What `list` says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listing {
    /// The newest one first.
    pub sessions: Vec<Listed>,
    /// How many more are older than those, and were left out by the limit.
    pub older: usize,
    /// How many there are in the folder, whatever somebody wants.
    pub there: usize,
    /// When at least one of these sessions worked in that period: what overlaps, and what one copied from another, is there
    /// once.
    pub working_ms: Ms,
    /// What they cost together in that period, with each request once. It is what `cost` says of all of them.
    pub cost: Cost,
    /// Some of these have something that is also in another session, or worked at the same time. There, what all of them did
    /// is less than what each one did, one after another.
    pub shared: bool,
    /// Some of these did something outside of that period too, and that is in what is said of each one, but not in what is
    /// said of all.
    pub partly: bool,
    /// What cannot be read of these sessions, and of those that nobody can tell what they are.
    pub unread: Vec<Unread>,
}

/// The sessions, the newest one first.
pub fn list(past: &Past, asked: &Asked, prices: &Prices) -> Listing {
    let Chosen { all, older, unread } = some(past, asked, prices);
    let period = &asked.period;
    let each: Vec<Ms> = all.iter().map(|one| period.worked(&one.work)).collect();
    let together = Work::of(all.iter().flat_map(|one| one.work.spans()).copied().collect());
    let working_ms = if crate::broken(174) { each.iter().sum::<Ms>() } else { period.worked(&together) };
    let copied = || all.iter().flat_map(|one| &one.copied);
    let requests = || all.iter().flat_map(|one| one.requests());
    Listing {
        older,
        there: past.sessions().len(),
        working_ms,
        cost: prices.cost(requests().filter(|one| period.has(one.at) || crate::broken(175))),
        shared: (each.iter().sum::<Ms>() > working_ms && !crate::broken(176))
            || (copied().any(|one| period.has(one.at)) && !crate::broken(177)),
        partly: (all.iter().zip(&each).any(|(one, inside)| *inside < one.listed.working_ms) && !crate::broken(178))
            || (requests().any(|one| !period.has(one.at)) && !crate::broken(179))
            || (copied().any(|one| !period.has(one.at)) && !crate::broken(180)),
        unread,
        sessions: all.into_iter().map(|one| one.listed).collect(),
    }
}

/// A session, as a list says it. Nothing, if nobody said or did anything in it.
pub fn listed(session: &Session, prices: &Prices) -> Option<Listed> {
    Some(said(session, &times(session)?, &once(session), prices))
}

/// The same, for whoever knows already when everybody worked and has the requests, each one once.
pub(super) fn said(session: &Session, times: &Times, requests: &[(usize, &Request)], prices: &Prices) -> Listed {
    let (started, ended) = times.whole;
    let (elapsed_ms, working_ms) = (ended - started, times.work.total());
    let mut one = Listed {
        session: session.id.clone(),
        project: session.project.clone(),
        started: Utc(started),
        ended: Utc(ended),
        elapsed_ms,
        working_ms,
        waiting_ms: elapsed_ms - working_ms,
        rounds: times.rounds.len(),
        agents: session.agents.len().saturating_sub(usize::from(!crate::broken(181))),
        most_at_once: at_once(times).most,
        requests: requests.len(),
        tokens: requests.iter().map(|(_, request)| request.tokens).sum(),
        cost: prices.cost(requests.iter().map(|(_, request)| *request)),
        broken_lines: session.broken,
        unread: session.unread.clone(),
    };
    let all_read = one.all_read();
    one.cost = at_least(one.cost, all_read);
    one
}
