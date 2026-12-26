//! When somebody worked: the stretches of each agent, how many of them at once, and round by round.

use super::prices::{Bill, Prices};
use crate::answer::{AtOnce, Round};
use crate::facts::{Agent, Mark, Moment, Request, Session, Span, What, union};

/// The stretches of an agent, by the clock: from each message until the latest of its lines before the next one. A
/// message without any line after it is none. Two of them only overlap if the clock went back.
pub(super) fn stretches(marks: &[Mark]) -> Vec<Span> {
    let mut all = Vec::new();
    let mut open: Option<(Moment, Option<Moment>)> = None;
    let mut close = |open: Option<(Moment, Option<Moment>)>| {
        if let Some((start, Some(end))) = open {
            all.push(Span::new(start, end));
        }
    };
    for mark in marks {
        match mark.what {
            What::Message { .. } => close(open.replace((mark.at, None))),
            What::Wrote | What::Answered => {
                if let Some((_, end)) = &mut open {
                    *end = Some(end.map_or(mark.at, |end| end.max(mark.at)));
                }
            }
        }
    }
    close(open);
    all.sort_unstable();
    all
}

/// How long all of these are, each one from its start until its end. A file can say that thousands of them took centuries.
pub(super) fn long(spans: &[Span]) -> i64 {
    spans.iter().fold(0, |sum, span| sum.saturating_add(span.ms()))
}

/// The first moment that these agents know of, whatever happened in it.
pub(super) fn first_known<'a>(agents: impl IntoIterator<Item = &'a Agent>) -> Option<Moment> {
    let known = |agent: &'a Agent| {
        let requests = agent.requests.iter().map(|request| request.at);
        agent.marks.iter().map(|mark| mark.at).chain(requests)
    };
    agents.into_iter().flat_map(known).min()
}

/// How many of these moments are in none of these stretches, that come by the clock. Both ends are in a stretch.
pub(super) fn outside(stretches: &[Span], moments: impl Iterator<Item = Moment>) -> i64 {
    // Until when the ones up to each one get. One that started long ago can end after the next one.
    let mut until: Vec<Moment> = stretches.iter().map(|span| span.end()).collect();
    for at in 1..until.len() {
        until[at] = until[at].max(until[at - 1]);
    }
    let inside = |moment: Moment| {
        let started = stretches.partition_point(|span| span.start() <= moment);
        started > 0 && moment <= until[started - 1]
    };
    moments.filter(|&moment| !inside(moment)).count() as i64
}

/// From when until when: the first start and the last end of these stretches. Without any, `known` is both.
pub(super) fn ends<'a>(
    stretches: impl Iterator<Item = &'a Span> + Clone,
    known: impl FnOnce() -> Option<Moment>,
) -> (Option<Moment>, Option<Moment>) {
    let started = stretches.clone().map(|span| span.start()).min();
    let ended = stretches.map(|span| span.end()).max();
    if started.is_some() {
        return (started, ended);
    }
    let known = known();
    (known, known)
}

/// When a session worked.
pub(super) struct Clock {
    /// The stretches of each agent, in the order of the agents.
    pub stretches: Vec<Vec<Span>>,
    /// When at least one was working.
    pub busy: Vec<Span>,
    /// When the first stretch starts.
    pub started: Option<Moment>,
    /// When the last one ends.
    pub ended: Option<Moment>,
}

impl Clock {
    pub(super) fn of(session: &Session) -> Self {
        let stretches: Vec<_> = session.agents.iter().map(|agent| stretches(&agent.marks)).collect();
        let busy = union(stretches.iter().flatten().copied().collect());
        let (started, ended) = ends(stretches.iter().flatten(), || first_known(&session.agents));
        Self { stretches, busy, started, ended }
    }

    pub(super) fn elapsed_ms(&self) -> i64 {
        self.started.zip(self.ended).map_or(0, |(started, ended)| Span::new(started, ended).ms())
    }

    pub(super) fn working_ms(&self) -> i64 {
        long(&self.busy)
    }
}

/// How many agents worked at the same time. When nobody did is `waiting_ms`.
pub(super) fn at_once(clock: &Clock, waiting_ms: i64) -> AtOnce {
    // An end goes before a start of the same moment, so there are never more than there were.
    let changes = |stretches: &Vec<Span>| {
        union(stretches.clone()).into_iter().flat_map(|span| [(span.start(), true), (span.end(), false)])
    };
    let mut changes: Vec<(Moment, bool)> = clock.stretches.iter().flat_map(changes).collect();
    changes.sort_unstable();
    let mut ms = vec![0; clock.stretches.len() + 1];
    let mut working = 0_usize;
    for (at, &(moment, starts)) in changes.iter().enumerate() {
        if starts {
            working += 1
        } else {
            working -= 1
        }
        if let Some(&(next, _)) = changes.get(at + 1) {
            ms[working] += next.0 - moment.0;
        }
    }
    ms[0] = waiting_ms;
    let most = ms.iter().skip(1).rposition(|&ms| ms > 0).map_or(0, |at| at + 1);
    AtOnce { most, ms: ms.into_iter().take(most + 1).enumerate().collect() }
}

/// When a person wrote something, in the order of the files.
pub(super) fn person(session: &Session) -> impl Iterator<Item = Moment> {
    let marks = session.agents.iter().flat_map(|agent| &agent.marks);
    marks.filter(|mark| mark.what == What::Message { person: true }).map(|mark| mark.at)
}

/// Round by round, by the clock: each one ends where the next one starts, and has what all the agents did in between.
/// What comes before the first one is in none.
pub(super) fn by_round(session: &Session, clock: &Clock, prices: &Prices) -> Vec<Round> {
    let mut starts: Vec<Moment> = person(session).collect();
    starts.sort_unstable();
    let mut requests: Vec<&Request> = session.agents.iter().flat_map(|agent| &agent.requests).collect();
    requests.sort_unstable_by_key(|request| request.at);
    let mut requests = requests.into_iter().peekable();
    let mut busy = clock.busy.as_slice();
    let round = |(at, &started): (usize, &Moment)| {
        let next = starts.get(at + 1).copied();
        // One round after the other, because there can be hundreds of thousands.
        let mut bill = Bill::default();
        while let Some(request) = requests.next_if(|request| next.is_none_or(|next| request.at < next)) {
            if started <= request.at {
                bill.add(request);
            }
        }
        let ended = next.or(clock.ended).map_or(started, |ended| ended.max(started));
        // What ended before this one is of no other either.
        busy = &busy[busy.partition_point(|span| span.end() <= started)..];
        let within = busy.iter().take_while(|span| span.start() < ended);
        let working_ms = within.map(|span| Span::new(span.start().max(started), span.end().min(ended)).ms()).sum();
        Round { n: at + 1, started, ended, working_ms, requests: bill.requests(), cost: bill.cost(prices) }
    };
    starts.iter().enumerate().map(round).collect()
}
