//! Who the end was waiting for: the time that a session worked, without holes or overlaps, and whose each piece is.
//!
//! Each moment goes from the main one down, until somebody has it:
//!
//! 1. Whoever is waiting for agents gives it to the last of them to finish, also before that one has written anything.
//! 2. If not, whoever is working has it.
//! 3. If not, it goes to the child whose branch, itself and all below it, goes on for longest without a pause.
//! 4. And if there is none, whoever got it has it.
//!
//! Each agent has the three answers ready, by the clock, and a finger on each one that only goes forward. So a piece
//! costs as much as the way down, and not as much as all the children.

use super::stretch::Clock;
use crate::answer::Step;
use crate::facts::{Agent, Call, Moment, Session, Span, What, above, union};
use std::cmp::Reverse;
use std::collections::HashMap;

/// By the clock, and adding up to how long the session worked.
pub(super) fn path(session: &Session, clock: &Clock) -> Vec<Step> {
    let agents = &session.agents;
    let above = above(agents.iter().map(|agent| (agent.called(), agent.parent.called())));
    let mut children = vec![Vec::new(); agents.len()];
    above.iter().enumerate().skip(1).for_each(|(child, &parent)| children[parent].push(child));

    // Each one after whoever is above it. From the last one, its children are ready before it. Without calling itself,
    // because a file can say that thousands of agents are one below another.
    let mut order: Vec<usize> = (0..agents.len().min(1)).collect();
    let mut next = 0;
    while let Some(&agent) = order.get(next) {
        order.extend(&children[agent]);
        next += 1;
    }
    let mut branches: Vec<Vec<Span>> = vec![Vec::new(); agents.len()];
    let mut lanes: Vec<Lane> = agents.iter().map(|_| Lane::default()).collect();
    for &agent in order.iter().rev() {
        let below = children[agent].iter().flat_map(|&child| {
            let branch = std::mem::take(&mut branches[child]);
            branch.into_iter().map(move |span| (span, child))
        });
        let below: Vec<(Span, usize)> = below.collect();
        let work = union(clock.stretches[agent].clone());
        branches[agent] = union(work.iter().copied().chain(below.iter().map(|&(span, _)| span)).collect());
        lanes[agent] = Lane {
            waits: Track::new(waits(agents, &clock.stretches, agent, &children[agent])),
            work: Track::new(work.into_iter().map(|span| (span, agent)).collect()),
            below: Track::new(longest(below)),
        };
    }

    // Everybody is below the main one, so its branch is when the session worked.
    let mut pieces: Vec<(usize, Span)> = Vec::new();
    for span in branches.first().into_iter().flatten() {
        let mut now = span.start();
        while now < span.end() {
            let (whose, until) = whose(&mut lanes, now, span.end());
            match pieces.last_mut() {
                Some((last, piece)) if *last == whose && piece.end() == now => *piece = Span::new(piece.start(), until),
                _ => pieces.push((whose, Span::new(now, until))),
            }
            now = until;
        }
    }
    let step = |(agent, piece): (usize, Span)| Step {
        agent: agents[agent].called().to_owned(),
        started: piece.start(),
        ms: piece.ms(),
    };
    pieces.into_iter().map(step).collect()
}

/// The three answers of an agent.
#[derive(Default)]
struct Lane {
    /// While it waits for agents, the last one to finish.
    waits: Track,
    /// While it works, itself.
    work: Track,
    /// The child whose branch goes on for longest.
    below: Track,
}

/// Who has this moment, and until when that is so. The moments that somebody asks for only go forward.
fn whose(lanes: &mut [Lane], now: Moment, mut until: Moment) -> (usize, Moment) {
    let mut agent = 0;
    loop {
        let lane = &mut lanes[agent];
        let next = match lane.waits.at(now, &mut until) {
            Some(last) => Some(last),
            None if lane.work.at(now, &mut until).is_some() => None,
            None => lane.below.at(now, &mut until),
        };
        match next {
            Some(child) => agent = child,
            None => return (agent, until),
        }
    }
}

/// Pieces of time by the clock, whose each one is, and a finger on the first that has not ended. They do not overlap,
/// and each one takes some time.
#[derive(Default)]
struct Track {
    pieces: Vec<(Span, usize)>,
    finger: usize,
}

impl Track {
    fn new(pieces: Vec<(Span, usize)>) -> Self {
        Self { pieces, finger: 0 }
    }

    /// Whose this moment is. `until` comes nearer if this answer changes before.
    fn at(&mut self, now: Moment, until: &mut Moment) -> Option<usize> {
        while self.pieces.get(self.finger).is_some_and(|(span, _)| span.end() <= now) {
            self.finger += 1;
        }
        let &(span, whose) = self.pieces.get(self.finger)?;
        let here = span.start() <= now;
        *until = (*until).min(if here { span.end() } else { span.start() });
        here.then_some(whose)
    }
}

/// At each moment, the one of these that ends last, and the first agent if several do.
fn longest(mut all: Vec<(Span, usize)>) -> Vec<(Span, usize)> {
    all.sort_unstable_by_key(|&(span, whose)| (span.start(), Reverse(span.end()), whose));
    let mut pieces: Vec<(Span, usize)> = Vec::with_capacity(all.len());
    for (span, whose) in all {
        if let Some((last, who)) = pieces.last_mut() {
            // The last piece is always the one that ends last of all those that have started.
            if (span.end(), Reverse(whose)) <= (last.end(), Reverse(*who)) {
                continue;
            }
            if span.start() < last.end() {
                *last = Span::new(last.start(), span.start());
            }
            if last.ms() == 0 {
                pieces.pop();
            }
        }
        pieces.push((span, whose));
    }
    pieces
}

/// When an agent waits for others, and who is the last of them to finish.
///
/// A wait goes from a line of the agent until the last result before its next line. If a tool of its own ends after all
/// the agents, it is its own work and not a wait for them.
fn waits(agents: &[Agent], stretches: &[Vec<Span>], agent: usize, children: &[usize]) -> Vec<(Span, usize)> {
    if children.is_empty() {
        return Vec::new();
    }
    let used = Used::of(agents, stretches, agent, children);
    let mut waits = Vec::new();
    let (mut wrote, mut results) = (None, Vec::new());
    let mut close = |wrote: Option<Moment>, results: &mut Vec<Moment>| {
        results.sort_unstable();
        results.dedup();
        if let (Some(from), Some(&to)) = (wrote, results.last())
            && from < to
            && let Some(last) = used.last(from, to, results)
        {
            waits.push((Span::new(from, to), last));
        }
        results.clear();
    };
    for mark in &agents[agent].marks {
        match mark.what {
            What::Wrote => close(wrote.replace(mark.at), &mut results),
            What::Answered => results.push(mark.at),
            What::Message { .. } => {}
        }
    }
    close(wrote, &mut results);

    // Two of them overlap only if the clock went back: then the one that started before goes on until its end.
    waits.sort_by_key(|(span, _)| span.start());
    let mut until = None;
    waits.retain_mut(|(span, _)| {
        let start = until.map_or(span.start(), |until| span.start().max(until));
        *span = Span::new(start, span.end());
        until = until.max(Some(span.end()));
        span.ms() > 0
    });
    waits
}

/// What an agent can wait for, by when its result came.
struct Used {
    /// The calls that launched somebody: when each one was asked for, and whom.
    launched: HashMap<Moment, Vec<(Moment, usize)>>,
    /// The tools that it used itself: when the first of those that end here was asked for.
    own: HashMap<Moment, Moment>,
    /// When the stretches of each child that says its call end.
    children: HashMap<usize, Ends>,
    /// The same, for all the children of which nobody knows the call. They can be of any wait.
    unknown: Ends,
}

impl Used {
    fn of(agents: &[Agent], stretches: &[Vec<Span>], agent: usize, children: &[usize]) -> Self {
        let mut by_call: HashMap<&str, Vec<usize>> = HashMap::new();
        let (mut known, mut unknown) = (HashMap::new(), Vec::new());
        for &child in children {
            let ends = stretches[child].iter().map(|&span| (span, child));
            match &agents[child].launched_by {
                Some(call) => {
                    by_call.entry(call).or_default().push(child);
                    known.insert(child, Ends::of(ends));
                }
                None => unknown.extend(ends),
            }
        }
        let mut launched: HashMap<Moment, Vec<(Moment, usize)>> = HashMap::new();
        let mut own: HashMap<Moment, Moment> = HashMap::new();
        for call in &agents[agent].calls {
            let Some(ended) = call.ended else { continue };
            if let Some(children) = by_call.get(call.id.as_str()) {
                launched.entry(ended).or_default().extend(children.iter().map(|&child| (call.at, child)));
            } else if !launches(call) {
                own.entry(ended).and_modify(|first| *first = call.at.min(*first)).or_insert(call.at);
            }
        }
        Self { launched, own, children: known, unknown: Ends::of(unknown.into_iter()) }
    }

    /// The last agent to finish in a wait with these results. Nothing if a tool of its own finished after it. Results
    /// are found by their time, and a call that was asked for when the wait ended is of the next one.
    fn last(&self, from: Moment, to: Moment, results: &[Moment]) -> Option<usize> {
        let own = results.iter().filter(|result| self.own.get(result).is_some_and(|&asked| asked < to)).max();
        let launched = results.iter().filter_map(|result| self.launched.get(result)).flatten();
        let known = launched.filter(|(asked, _)| *asked < to).filter_map(|(_, child)| self.children.get(child));
        let ends = known.chain([&self.unknown]).filter_map(|ends| ends.last(from, to));
        let (end, child) = ends.max_by_key(|&(end, child)| (end, Reverse(child)))?;
        own.is_none_or(|&own| own <= end).then_some(child)
    }
}

/// Whether a tool launches agents. One without a file of its agent is not work of whoever used it either.
fn launches(call: &Call) -> bool {
    matches!(&*call.tool, "Agent" | "Task" | "Workflow")
}

/// When some stretches end, by the clock, each moment once.
struct Ends(Vec<End>);

struct End {
    at: Moment,
    /// The first agent with a stretch that ends here.
    any: usize,
    /// The first one whose stretch takes some time.
    long: Option<usize>,
}

impl Ends {
    fn of(stretches: impl Iterator<Item = (Span, usize)>) -> Self {
        let mut all: Vec<_> = stretches.map(|(span, whose)| (span.end(), whose, span.ms() > 0)).collect();
        all.sort_unstable();
        let mut ends: Vec<End> = Vec::new();
        for (at, whose, long) in all {
            let long = long.then_some(whose);
            match ends.last_mut() {
                Some(last) if last.at == at => last.long = last.long.or(long),
                _ => ends.push(End { at, any: whose, long }),
            }
        }
        Self(ends)
    }

    /// The last of these that touches this wait and ends in it, and whose it is. One that takes no time does not touch
    /// a wait that ends at the same moment.
    fn last(&self, from: Moment, to: Moment) -> Option<(Moment, usize)> {
        let until = self.0.partition_point(|end| end.at <= to);
        let whose = |end: &End| if end.at < to { Some(end.any) } else { end.long };
        let last = self.0[..until].iter().rev().find_map(|end| Some((end.at, whose(end)?)));
        last.filter(|&(end, _)| from < end)
    }
}
