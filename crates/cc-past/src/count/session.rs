//! One session with all its agents: who hangs from whom, when somebody worked, and what belongs to each one.

use super::time::{date, length, total, union};
use super::used::Used;
use crate::answer::Summary;
use crate::prices::Prices;
use crate::read::meta::{Meta, Parent};
use crate::read::transcript::{Call, Key, Request, Span, Transcript};
use crate::read::{Read, Subagent};
use std::collections::{HashMap, HashSet};

/// The id of the main agent.
const MAIN: &str = "main";

/// A session in which somebody has worked.
#[derive(Debug)]
pub struct Session {
    pub id: String,
    pub project: Option<String>,
    /// The main agent, always, and then the others by when they began.
    pub agents: Vec<Agent>,
    /// When the person wrote, in order.
    pub people: Vec<i64>,
    /// The time in which at least one worked.
    pub worked: Vec<Span>,
    /// From the first moment to the last one.
    pub whole: Span,
    pub broken: u64,
    pub unread: u64,
}

/// An agent of a session.
#[derive(Debug, Default)]
pub struct Agent {
    pub id: String,
    pub name: Option<String>,
    pub kind: Option<String>,
    /// Who launched it, as far as its files say.
    pub parent: Option<String>,
    /// The place of the agent from which it hangs. The main one hangs from itself.
    pub above: usize,
    pub effort: Option<String>,
    /// The call that launched it.
    pub call: Option<Key>,
    /// Its stretches, by when they began.
    pub spans: Vec<Span>,
    pub errands: Vec<Span>,
    /// Without those that belong to another agent.
    pub requests: Vec<Request>,
    /// All that its file has.
    pub calls: Vec<Call>,
}

impl Session {
    /// Puts together what the files say. Nothing if nobody has worked.
    pub fn of(id: &str, read: Read) -> Option<Self> {
        let Read { main, agents: others, unread } = read;
        let mut main = main.unwrap_or_default();
        let mut people = std::mem::take(&mut main.people);
        people.sort_unstable();
        let mut broken = main.broken;
        let mut places = vec![std::mem::take(&mut main.place)];
        let mut agents = Vec::new();
        for Subagent { id, mut lines, meta } in others {
            broken += lines.broken;
            places.push(std::mem::take(&mut lines.place));
            agents.push(Agent::of(id, lines, meta));
        }
        agents.sort_by(|one, other| (one.order(), &one.id).cmp(&(other.order(), &other.id)));
        agents.insert(0, Agent::main(main));
        hang(&mut agents);
        share(&mut agents);

        let spans = || agents.iter().flat_map(|agent| &agent.spans);
        let whole = Span { from: spans().map(|span| span.from).min()?, to: spans().map(|span| span.to).max()? };
        let worked = union(spans().copied());
        // The one that gives its name to the folder is the place of the session. The others are where it went from there.
        let fitting = places.iter().find_map(|place| place.fitting.clone());
        let project = fitting.or_else(|| places.into_iter().find_map(|place| place.first));
        Some(Self { id: id.to_owned(), project, agents, people, worked, whole, broken, unread })
    }

    /// From the outside.
    pub fn summary(&self, prices: &Prices) -> Summary {
        let used = Used::of(self.agents.iter().flat_map(|agent| &agent.requests));
        let (elapsed_ms, working_ms) = (length(self.whole), total(&self.worked));
        Summary {
            session: self.id.clone(),
            project: self.project.clone(),
            started: date(self.whole.from),
            ended: date(self.whole.to),
            elapsed_ms,
            working_ms,
            waiting_ms: elapsed_ms - working_ms,
            rounds: self.people.len() as u64,
            agents: self.agents.len() as u64 - 1,
            requests: used.requests,
            tokens: used.tokens,
            money: used.money(prices),
            broken_lines: self.broken,
            unread_files: self.unread,
        }
    }
}

impl Agent {
    fn of(id: String, lines: Transcript, meta: Option<Meta>) -> Self {
        let parent = match &meta {
            Some(Meta { parent: Parent::Agent(id), .. }) => Some(id.clone()),
            Some(Meta { parent: Parent::Unsaid, .. }) => Some(MAIN.to_owned()),
            Some(Meta { parent: Parent::Unknown, .. }) | None => None,
        };
        let Meta { kind, name, effort, call, .. } = meta.unwrap_or_default();
        let effort = effort.or_else(|| lines.effort.as_deref().map(str::to_owned));
        let Transcript { mut stretches, errands, requests, mut calls, .. } = lines;
        // A clock that jumps back can put one before those that came earlier in the file. A call says in which one it was
        // by its place, so it learns the new one.
        let mut order: Vec<usize> = (0..stretches.len()).collect();
        order.sort_by_key(|place| stretches[*place].from);
        if !order.is_sorted() {
            let mut fresh = vec![0; order.len()];
            order.iter().enumerate().for_each(|(now, before)| fresh[*before] = now);
            calls.iter_mut().for_each(|call| call.stretch = fresh[call.stretch]);
            stretches = order.iter().map(|place| stretches[*place]).collect();
        }
        Self { id, name, kind, parent, above: 0, effort, call, spans: stretches, errands, requests, calls }
    }

    fn main(lines: Transcript) -> Self {
        Self { kind: Some(MAIN.to_owned()), parent: None, ..Self::of(MAIN.to_owned(), lines, None) }
    }

    /// Those that never began go last.
    fn order(&self) -> (bool, i64) {
        let began = self.spans.first().map(|span| span.from);
        (began.is_none(), began.unwrap_or_default())
    }
}

/// Says from whom each agent hangs. Whoever has a parent that nobody knows, or is its own ancestor, hangs from the main one.
fn hang(agents: &mut [Agent]) {
    let places: HashMap<&str, usize> = agents.iter().enumerate().map(|(place, agent)| (&*agent.id, place)).collect();
    let says: Vec<usize> = agents
        .iter()
        .map(|agent| agent.parent.as_deref().and_then(|id| places.get(id)).copied().unwrap_or(0))
        .collect();
    let circle = |place: usize| {
        let mut above = says[place];
        // Nobody has more ancestors than agents there are.
        for _ in 0..says.len() {
            if above == 0 || above == place {
                break;
            }
            above = says[above];
        }
        above == place
    };
    let above: Vec<usize> = (0..says.len()).map(|place| if circle(place) { 0 } else { says[place] }).collect();
    agents.iter_mut().zip(above).for_each(|(agent, above)| agent.above = above);
}

/// What two agents have belongs to the first one of them: the main one, or the one that began before.
fn share(agents: &mut [Agent]) {
    let mut seen = HashSet::new();
    for agent in agents {
        agent.requests.retain(|request| seen.insert(request.key));
    }
}
