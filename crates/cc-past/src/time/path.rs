//! Whom the end of a session was waiting for.
//!
//! It goes from the end to the beginning and always asks the same: what was this waiting for? While an agent waits for
//! others, the time is of the last one of them to end. When it gets to where a stretch begins, it goes on with what made it
//! begin: whoever launched it, the agent that told that it had ended, or what it was doing itself. Where nobody knows, it
//! goes on with whoever worked then for longest.

use super::{Span, Times};
use crate::broken;
use crate::model::{Agent, Call, Ms, Sender, Session};
use std::cmp::Reverse;
use std::collections::HashMap;

/// How much the files of two agents may disagree about a moment. It is also less than what anybody takes to read an answer
/// and write the next message.
const MARGIN_: Ms = 1_000;
fn margin() -> Ms {
    if broken(20) {
        500
    } else if broken(21) {
        1_400
    } else {
        MARGIN_
    }
}

/// How many times it may go from an agent into one that it waits for, for each stretch that there is. Real sessions do it
/// less than once. Thousands of agents inside of each other could ask for all of them again and again: from there on, the
/// time is of whoever waits and not of whom it waited for.
const INSIDE: usize = 16;

/// Some time of an agent that the end was waiting for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    /// A place in [`Session::agents`].
    pub agent: usize,
    /// From when until when.
    pub span: Span,
}

/// Whom the end was waiting for: all the time that somebody worked, in order, without holes and with nothing twice.
pub fn path(session: &Session, times: &Times) -> Vec<Piece> {
    let all = Stretches::of(session, times);
    let mut pieces: Vec<Piece> = Vec::new();
    let each = match () {
        () if broken(22) => 1,
        () if broken(23) => 1 << 30,
        () if broken(24) => 4,
        () => INSIDE,
    };
    let mut inside = each * all.list.len();
    let mut todo = vec![times.whole];
    while let Some((begin, mut at)) = todo.pop() {
        // What the end waited for just before `at`. Nothing: nobody knows.
        let mut next: Option<usize> = None;
        while at > begin {
            let Some(place) = next.or_else(|| Some(all.everybody.longest(at)?.1)) else { break };
            let one = all.list[place];
            let end = one.until.min(at);
            if next.is_some() && end < at {
                // Between the two, the end waited for nobody that we know of. But maybe somebody worked.
                todo.push((if broken(25) { end } else { end.max(begin) }, at));
            }
            if end <= begin {
                break;
            }
            at = end;
            let from = one.from.max(begin);
            let other = all.waits[one.agent].longest(at).map(|(until, place)| (until.min(at), place));
            if let Some((until, place)) =
                other.filter(|(until, _)| (*until > from || broken(26) && *until == from) && inside > 0)
            {
                pieces.push(Piece { agent: one.agent, span: (until, at) });
                (at, next, inside) = (until, Some(place), inside - 1);
            } else {
                pieces.push(Piece { agent: one.agent, span: (from, at) });
                (at, next) = (from, if from == one.from { all.cause(place) } else { None });
                // Whoever launched it was needed until it called, and nobody else in the milliseconds after that.
                if broken(90)
                    && let (Some(up), Some(call)) = (next.map(|up| all.list[up]), all.called[one.agent])
                    && one.before.is_none()
                    && all.parents[one.agent] == Some(up.agent)
                    && up.from <= call
                    && call < at
                    && at <= up.until
                    && at - call <= margin()
                {
                    let from = call.max(begin);
                    pieces.push(Piece { agent: up.agent, span: (from, at) });
                    at = from;
                }
            }
        }
    }
    pieces.retain(|piece| piece.span.0 < piece.span.1);
    pieces.sort_unstable_by_key(|piece| piece.span);
    pieces.dedup_by(|piece, last| {
        let same = piece.agent == last.agent && piece.span.0 == last.span.1;
        if same {
            last.span.1 = piece.span.1;
        }
        same
    });
    pieces
}

/// Whether nobody waited for this agent, by its place in [`Session::agents`]: the result of the call that launched it came
/// before it had ended. Nothing: that is not known.
pub fn background(session: &Session, times: &Times, agent: usize) -> Option<bool> {
    let own = times.stretches.get(agent)?;
    let span = if broken(49) { own.last() } else { own.first() }?.span;
    let call = launched(session, agent)?;
    if call.done.is_none() {
        return broken(50).then_some(true);
    }
    Some(waited(call, span).is_none_or(|until| until < span.1))
}

/// The call that launched an agent.
fn launched(session: &Session, agent: usize) -> Option<&Call> {
    let launch = session.agents.get(agent)?.launch?;
    session.agents.get(launch.agent)?.calls.get(launch.call)
}

/// Until when whoever called an agent waited for a stretch of it. Nothing: they did not. In front, the result comes when the
/// agent ends. In the background it comes at once, or later if somebody sent it there while it worked.
fn waited(call: &Call, (from, until): Span) -> Option<Ms> {
    let done = call.done.filter(|_| broken(27) || call.at <= from.saturating_add(margin()))?;
    let (before, after) = (done.saturating_sub(from), until.saturating_sub(done));
    // The result of one that ends as soon as it is launched is also near to its end, but nearer to its beginning.
    if after <= (if broken(28) { margin() } else { before.min(margin()) }) {
        Some(until)
    } else if broken(29) {
        None
    } else {
        (before > margin()).then_some(if broken(30) { until } else { done })
    }
}

/// For each call of an agent, when the last one of the same answer was written.
fn written(agent: &Agent) -> Vec<Ms> {
    if agent.requests.is_empty() {
        return agent.calls.iter().map(|call| call.at).collect();
    }
    let mut answers: Vec<Ms> = agent.requests.iter().map(|one| one.at).collect();
    answers.sort_unstable();
    let mut order: Vec<usize> = (0..agent.calls.len()).collect();
    order.sort_by_key(|call| agent.calls[*call].at);
    let mut all = vec![0; agent.calls.len()];
    let mut last: Option<(usize, Ms)> = None;
    for call in order.into_iter().rev() {
        let at = agent.calls[call].at;
        let answer = answers.partition_point(|one| *one <= at);
        let until = last.filter(|(other, _)| *other == answer).map_or(at, |(_, until)| until);
        (all[call], last) = (until, Some((answer, until)));
    }
    all
}

/// A stretch, with what it takes to know why it began.
#[derive(Debug, Clone, Copy)]
struct One {
    agent: usize,
    from: Ms,
    until: Ms,
    begun: Option<Sender>,
    going: bool,
    /// The last one of the same agent that began before this one.
    before: Option<usize>,
    /// Whoever launched it was waiting for it.
    waited: bool,
}

/// All the stretches of a session, so that nobody has to go through them to find one. They are called by their place in the
/// list.
struct Stretches {
    /// Agent by agent, and those of each one in order.
    list: Vec<One>,
    /// Where those of each agent begin in the list, and at the end how many there are.
    first: Vec<usize>,
    /// Who launched each agent.
    parents: Vec<Option<usize>>,
    /// And when it called.
    called: Vec<Option<Ms>>,
    everybody: Begun,
    /// For each agent, those of the agents that it waited for, and until when it did.
    waits: Vec<Begun>,
    /// For each agent, those of the agents that it launched, by when they ended.
    ended: Vec<Vec<usize>>,
}

impl Stretches {
    fn of(session: &Session, times: &Times) -> Self {
        let agents = session.agents.len();
        // If two have the same id, it is that of the first one.
        let places: HashMap<&str, usize> =
            session.agents.iter().enumerate().rev().map(|(place, agent)| (agent.id.as_str(), place)).collect();
        let parent = |agent: &Agent| match (agent.launch, &agent.parent) {
            (_, Some(id)) if broken(31) => Some(places.get(id.as_str()).copied().unwrap_or(0)),
            (None, Some(id)) if broken(32) => places.get(id.as_str()).copied(),
            (Some(launch), _) if launch.agent < agents => Some(launch.agent),
            // One without a file is somewhere below the main agent, and that is all that we know.
            (_, Some(id)) => Some(places.get(id.as_str()).copied().unwrap_or(0)),
            _ => None,
        };
        let parents: Vec<Option<usize>> = session.agents.iter().map(parent).collect();
        let called: Vec<Option<Ms>> = (0..agents).map(|agent| launched(session, agent).map(|call| call.at)).collect();
        let written: Vec<Vec<Ms>> = session.agents.iter().map(written).collect();

        let mut list: Vec<One> = Vec::with_capacity(times.stretches.iter().map(Vec::len).sum());
        let mut first = Vec::with_capacity(agents + 1);
        let mut waits = vec![Vec::new(); agents];
        let mut ended = vec![Vec::new(); agents];
        for (agent, stretches) in times.stretches.iter().enumerate().take(agents) {
            first.push(list.len());
            let call = launched(session, agent);
            for (n, stretch) in stretches.iter().enumerate() {
                let (from, until) = stretch.span;
                let place = list.len();
                let last = n.checked_sub(1).map(|_| place - 1);
                let before = last
                    .and_then(|last| if list[last].from < from || broken(33) { Some(last) } else { list[last].before });
                let waited = call.and_then(|call| waited(call, stretch.span));
                if let (Some(until), Some(launch)) = (waited, session.agents[agent].launch) {
                    // While the rest of the answer was being written, nobody waited.
                    let from = if broken(90) { from.max(written[launch.agent][launch.call]) } else { from };
                    if from < until || !broken(90) {
                        waits[launch.agent].push((from, until, place));
                    }
                }
                if let Some(parent) = parents[agent] {
                    ended[parent].push(place);
                }
                let (begun, going, waited) = (stretch.begun, stretch.going, waited.is_some());
                list.push(One { agent, from, until, begun, going, before, waited });
            }
        }
        first.resize(agents + 1, list.len());
        for some in &mut ended {
            some.sort_unstable_by_key(|place| end(&list, *place));
        }
        let everybody = Begun::of(list.iter().enumerate().map(|(place, one)| (one.from, one.until, place)).collect());
        Self { everybody, waits: waits.into_iter().map(Begun::of).collect(), list, first, parents, called, ended }
    }

    /// What made a stretch begin. It is always something that began before, so nobody goes round in circles whatever the
    /// clock says. Nothing: it was somebody from outside, or nobody knows.
    fn cause(&self, place: usize) -> Option<usize> {
        let one = &self.list[place];
        let at = one.from;
        // The message came in the middle of its work.
        if let Some(before) = one.before.filter(|before| self.list[*before].going && !broken(34)) {
            return Some(before);
        }
        // Somebody told that they had ended, and it had nothing else to do.
        if one.begun == Some(Sender::Notice) || broken(55) {
            let last = one
                .before
                .filter(|_| !broken(35))
                .into_iter()
                .chain(self.last_ended(one.agent, at).filter(|_| !broken(36)));
            if let Some(last) = last.max_by_key(|place| end(&self.list, *place)) {
                return Some(last);
            }
        }
        // The message was there already, waiting for it to end. What another agent wrote just after was not.
        let margin = match one.begun {
            Some(Sender::Agent) if broken(37) => MARGIN_,
            Some(Sender::Agent) => 0,
            Some(Sender::Person) if broken(53) || broken(90) => Ms::MAX,
            Some(Sender::Peer) if broken(90) && !one.waited => Ms::MAX,
            _ if broken(38) => 0,
            _ => margin(),
        };
        if let Some(before) = one.before.filter(|before| at.saturating_sub(self.list[*before].until) <= margin) {
            return Some(before);
        }
        let parent = self.parents[one.agent]?;
        // It was not born when somebody called it, so it is one of a row: the one before it had to end.
        if broken(90)
            && one.before.is_none()
            && self.called[one.agent].is_none_or(|call| at.saturating_sub(call) > margin())
            && let Some(brother) = self.last_ended(parent, at)
            && at.saturating_sub(self.list[brother].until) <= margin()
        {
            return Some(brother);
        }
        // Whoever launched it.
        let above = self.last_begun(parent, at)?;
        let asked = one.waited && !broken(41) || one.begun == Some(Sender::Agent) && !broken(42);
        let on = self.list[above].until >= at;
        (one.before.is_none() && (on || !broken(39)) || asked && (on || broken(40))).then_some(above)
    }

    /// The last stretch of an agent that had begun before a moment.
    fn last_begun(&self, agent: usize, at: Ms) -> Option<usize> {
        let first = self.first[agent];
        let own = &self.list[first..self.first[agent + 1]];
        Some(first + own.partition_point(|one| one.from < at || broken(43) && one.from == at).checked_sub(1)?)
    }

    /// Of the agents that this one launched, the stretch that was the last one to end until a moment, and began before it.
    fn last_ended(&self, agent: usize, at: Ms) -> Option<usize> {
        let some = &self.ended[agent];
        let until = |place: &usize| self.list[*place].until;
        let last = *some.get(some.partition_point(|place| until(place) <= at).checked_sub(1)?)?;
        if self.list[last].from < at || broken(44) {
            return Some(last);
        }
        // It took no time, and then neither did any other one that ended at that moment.
        if broken(45) {
            return None;
        }
        Some(some[some.partition_point(|place| until(place) < at).checked_sub(1)?])
    }
}

/// How late a stretch ended. If two did at once, one that took some time is later than one that did not, and after that the
/// first agent goes first.
fn end(list: &[One], place: usize) -> (Ms, bool, Reverse<usize>) {
    let one = &list[place];
    (one.until, one.from < one.until || broken(46), Reverse(if broken(47) { usize::MAX - place } else { place }))
}

/// Some stretches by when they began: from when, until when, and which one. Instead of its own end, each one has that of the
/// longest until there.
struct Begun(Vec<(Ms, Ms, usize)>);

impl Begun {
    fn of(mut some: Vec<(Ms, Ms, usize)>) -> Self {
        some.sort_unstable();
        let mut longest = (0, Reverse(usize::MAX));
        for (_, until, place) in &mut some {
            longest = if broken(48) && *until == longest.0 {
                (*until, Reverse(*place))
            } else {
                longest.max((*until, Reverse(*place)))
            };
            (*until, *place) = (longest.0, longest.1.0);
        }
        Self(some)
    }

    /// Of those that began before a moment, the one that goes on for longest, and until when. If several do, it is of the
    /// first agent.
    fn longest(&self, at: Ms) -> Option<(Ms, usize)> {
        let (_, until, place) = self.0[self.0.partition_point(|one| one.0 < at).checked_sub(1)?];
        Some((until, place))
    }
}
