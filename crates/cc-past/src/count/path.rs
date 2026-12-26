//! For whom the end was waiting: every moment in which somebody works belongs to exactly one agent.
//!
//! It goes from one moment in which something changes to the next one, and between them it asks whose the time is. That
//! begins with the main agent. If it waits for others, the moment is of the one that lets it wait the longest, and there
//! the question is the same again.

use super::session::Agent;
use super::time::union;
use crate::read::transcript::{Key, Span};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::rc::Rc;

/// How an agent launches another one, when no file says which call it was.
const LAUNCHES: [&str; 2] = ["Agent", "Task"];

/// A part of the time, and the place of the agent to which it belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub agent: usize,
    pub span: Span,
}

/// Something that begins or ends at a moment.
enum Change {
    /// The agent works until then, or no longer works.
    Works(Option<i64>),
    /// Something that another agent wants from it, until then.
    Errand(i64, bool),
    /// A call that launched these, by its place.
    Waits(usize, Rc<[usize]>, bool),
    /// Any other call, until then.
    Uses(i64, bool),
}

/// What is open at a moment for an agent.
#[derive(Default)]
struct Now {
    /// The end of its stretch, if it is in one.
    works: Option<i64>,
    /// How many work in it or below it.
    busy: usize,
    errands: Vec<i64>,
    waits: Vec<(usize, Rc<[usize]>)>,
    uses: Vec<i64>,
}

/// The agents, how they hang from each other, and what is open for each one.
struct Tree<'a> {
    agents: &'a [Agent],
    below: Vec<Vec<usize>>,
    now: Vec<Now>,
}

/// The path through these agents, in order. The first one is the main one, and the others come by when they began.
pub fn path(agents: &[Agent]) -> Vec<Part> {
    let mut below = vec![Vec::new(); agents.len()];
    for (place, agent) in agents.iter().enumerate().skip(1) {
        below[agent.above].push(place);
    }
    let mut tree = Tree { agents, below, now: agents.iter().map(|_| Now::default()).collect() };
    let mut changes = changes(agents);
    changes.sort_by_key(|(at, ..)| *at);

    let mut all: Vec<Part> = Vec::new();
    let mut changes = changes.into_iter().peekable();
    while let Some((from, agent, change)) = changes.next() {
        tree.change(agent, change);
        let Some(to) = changes.peek().map(|(at, ..)| *at).filter(|to| *to > from) else { continue };
        let Some(agent) = tree.whose() else { continue };
        match all.last_mut() {
            Some(last) if last.agent == agent && last.span.to == from => last.span.to = to,
            _ => all.push(Part { agent, span: Span { from, to } }),
        }
    }
    by_stretch(agents, all)
}

/// All that begins or ends, of all agents.
fn changes(agents: &[Agent]) -> Vec<(i64, usize, Change)> {
    let mut launched: HashMap<Key, Vec<usize>> = HashMap::new();
    for (place, agent) in agents.iter().enumerate() {
        if let Some(call) = agent.call {
            launched.entry(call).or_default().push(place);
        }
    }
    let launched: HashMap<Key, Rc<[usize]>> = launched.into_iter().map(|(call, them)| (call, them.into())).collect();

    let mut all = Vec::new();
    for (place, agent) in agents.iter().enumerate() {
        for span in union(agent.spans.iter().copied()) {
            all.extend([(span.from, place, Change::Works(Some(span.to))), (span.to, place, Change::Works(None))]);
        }
        for Span { from, to } in agent.errands.iter().copied().filter(|errand| errand.from < errand.to) {
            all.extend([(from, place, Change::Errand(to, true)), (to, place, Change::Errand(to, false))]);
        }
        let strays: Rc<[usize]> = strays(agents, place).into();
        for (nth, call) in agent.calls.iter().enumerate() {
            let named = launched.get(&call.key);
            let them = named.or((LAUNCHES.contains(&&*call.tool) && !strays.is_empty()).then_some(&strays));
            // Whoever waits for a call that never ended does it until it has something else to do.
            let to = call.to.unwrap_or(agent.spans[call.stretch].to);
            if to <= call.from {
                continue;
            }
            match (them, call.to) {
                (Some(them), _) => all.extend([
                    (call.from, place, Change::Waits(nth, them.clone(), true)),
                    (to, place, Change::Waits(nth, them.clone(), false)),
                ]),
                (None, Some(to)) => {
                    all.extend([(call.from, place, Change::Uses(to, true)), (to, place, Change::Uses(to, false))])
                }
                // Nobody knows when it ended, so nobody can say that it was after something.
                (None, None) => {}
            }
        }
    }
    all
}

/// Those that this agent can have launched with a call that no file names: nobody knows theirs, and no file says that it
/// was another agent.
fn strays(agents: &[Agent], launcher: usize) -> Vec<usize> {
    let its = |(place, agent): (usize, &Agent)| {
        let another = agent.above != 0 && agent.above != launcher;
        (place != launcher && agent.call.is_none() && !another).then_some(place)
    };
    agents.iter().enumerate().skip(1).filter_map(its).collect()
}

impl Tree<'_> {
    fn change(&mut self, agent: usize, change: Change) {
        let now = &mut self.now[agent];
        match change {
            Change::Works(until) => {
                now.works = until;
                let mut one = agent;
                loop {
                    let busy = &mut self.now[one].busy;
                    *busy = if until.is_some() { *busy + 1 } else { *busy - 1 };
                    if one == 0 {
                        break;
                    }
                    one = self.agents[one].above;
                }
            }
            Change::Errand(to, begins) => open(&mut now.errands, to, begins),
            Change::Uses(to, begins) => open(&mut now.uses, to, begins),
            Change::Waits(call, them, true) => now.waits.push((call, them)),
            Change::Waits(call, _, false) => now.waits.retain(|(open, _)| *open != call),
        }
    }

    /// To whom this moment belongs, or nobody if nobody works.
    fn whose(&self) -> Option<usize> {
        if self.now[0].busy == 0 {
            return None;
        }
        // Whoever is already here is not asked again, whatever the files say of who launched whom.
        let mut asked = vec![0];
        loop {
            let one = asked[asked.len() - 1];
            let now = &self.now[one];
            let next = if now.works.is_none() {
                self.last(self.below[one].iter(), &asked)
            } else {
                self.last(now.waits.iter().flat_map(|(_, them)| them.iter()), &asked)
            };
            match (next, now.works) {
                // A tool of its own was still running when they had ended.
                (Some((errand, _)), Some(_)) if now.uses.iter().any(|to| *to > errand) => return Some(one),
                (Some((_, next)), _) => asked.push(next),
                (None, Some(_)) => return Some(one),
                (None, None) => return self.last_working(one),
            }
        }
    }

    /// Of these, the one whose errand ends last, and when. Whoever has none now, or nobody at work, lets nobody wait.
    fn last<'a>(&self, them: impl Iterator<Item = &'a usize>, asked: &[usize]) -> Option<(i64, usize)> {
        let waited = them.copied().filter(|place| self.now[*place].busy > 0 && !asked.contains(place));
        let errands = waited.filter_map(|place| Some((*self.now[place].errands.iter().max()?, place)));
        // They are in the order in which they began, so on a tie it is the first place.
        errands.max_by_key(|(errand, place)| (*errand, Reverse(*place)))
    }

    /// Of those that work below this one, the one that ends last.
    fn last_working(&self, one: usize) -> Option<usize> {
        let mut last = None;
        let mut left = vec![one];
        while let Some(place) = left.pop() {
            let now = &self.now[place];
            if now.busy > 0 {
                last = last.max(now.works.map(|until| (until, Reverse(place))));
                left.extend(&self.below[place]);
            }
        }
        last.map(|(_, Reverse(place))| place)
    }
}

/// Notes that something with this end begins or ends.
fn open(all: &mut Vec<i64>, to: i64, begins: bool) {
    if begins {
        all.push(to);
    } else if let Some(place) = all.iter().position(|one| *one == to) {
        all.swap_remove(place);
    }
}

/// Cuts each part where a stretch of its agent ends and the next one begins at once, so that all of it is inside of one.
fn by_stretch(agents: &[Agent], parts: Vec<Part>) -> Vec<Part> {
    // How far somebody gets who begins in any of the stretches up to each one.
    let far = |agent: &Agent| {
        let ends = agent.spans.iter().scan(i64::MIN, |far, span| {
            *far = span.to.max(*far);
            Some(*far)
        });
        ends.collect::<Vec<i64>>()
    };
    let far: Vec<Vec<i64>> = agents.iter().map(far).collect();
    let mut all = Vec::with_capacity(parts.len());
    for Part { agent, span } in parts {
        let mut from = span.from;
        while from < span.to {
            let begun = agents[agent].spans.partition_point(|stretch| stretch.from <= from);
            let end = begun.checked_sub(1).map_or(span.to, |last| far[agent][last]);
            // It works all of this time, so there is always one that goes on.
            let to = if end > from { end.min(span.to) } else { span.to };
            all.push(Part { agent, span: Span { from, to } });
            from = to;
        }
    }
    all
}
