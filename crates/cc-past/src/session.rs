//! A session put together from its files: the main agent, the ones that were launched, and what each one did.

use crate::folder::{Found, called};
use crate::line::{self, About};
use crate::money::Spent;
use crate::track::{Track, Whose, names};
use lab_trace::{Span, covered, union};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The largest file that says what an agent is called.
const MOST_ABOUT: u64 = 1 << 20;
/// How many files are read at once, at most. Each one may need the memory of its longest line.
const MOST_THREADS: usize = 8;
/// What the main agent is called.
pub const MAIN: &str = "main";

/// One of the agents of a session.
#[derive(Debug, Clone, Default)]
pub(crate) struct Agent {
    /// [`MAIN`], or the name of its file.
    pub id: String,
    /// What it was launched for, in the words of whoever did.
    pub name: Option<String>,
    pub kind: Option<String>,
    /// Who launched it, if somebody says it.
    pub parent: Option<String>,
    /// Whether it has a file that says what it is called, and nothing there says that it is an agent of an agent.
    pub near: bool,
    pub effort: Option<String>,
    /// The use of the tool that launched it.
    pub call: Option<String>,
    pub track: Track,
}

/// A session.
#[derive(Debug, Clone)]
pub struct Session {
    pub(crate) id: String,
    /// The last folder of where it began.
    pub(crate) project: Option<String>,
    /// The main one is the first, and then as they began. No request is in two of them.
    pub(crate) agents: Vec<Agent>,
    /// When at least one of them worked.
    pub(crate) busy: Vec<Span>,
    /// From the beginning of the first stretch to the end of the last one. If nobody worked, what there is of messages and
    /// answers, to know at least when that was.
    pub(crate) bounds: Option<Span>,
}

impl Session {
    fn new(found: &Found, mut agents: Vec<Agent>) -> Self {
        agents[1..].sort_by(|a, b| {
            let when = |agent: &Agent| agent.track.bounds.map_or(u64::MAX, |bounds| bounds.0);
            (when(a), &a.id).cmp(&(when(b), &b.id))
        });
        // What is in several files counts for the first of them.
        let mut seen: HashSet<Box<str>> = HashSet::new();
        for agent in &mut agents {
            agent.track.requests.retain(|request| seen.insert(request.id.clone()));
        }
        let worked = agents.iter().filter(|agent| agent.track.stretches > 0);
        let worked: Vec<Span> = worked.filter_map(|agent| agent.track.bounds).collect();
        let any: Vec<Span> = agents.iter().filter_map(|agent| agent.track.bounds).collect();
        let whole = |all: &[Span]| {
            let first = all.iter().map(|bounds| bounds.0).min()?;
            Some((first, all.iter().map(|bounds| bounds.1).max()?))
        };
        let folders = || agents.iter().flat_map(|agent| &agent.track.folders);
        // It can go on with a session of another folder, whose lines are copied, and it can move while it goes on.
        let folder = folders().find(|folder| called(folder) == found.project).or_else(|| folders().next());
        Self {
            id: found.session.clone(),
            project: folder.map(|folder| last(folder).to_owned()),
            busy: union(agents.iter().flat_map(|agent| agent.track.spans.iter().copied()).collect()),
            bounds: whole(&worked).or_else(|| whole(&any)),
            agents,
        }
    }

    /// The main agent.
    pub(crate) fn main(&self) -> &Agent {
        &self.agents[0]
    }

    /// Whether anybody said or did anything.
    pub(crate) fn happened(&self) -> bool {
        self.bounds.is_some() || self.agents.len() > 1 || !self.main().track.requests.is_empty()
    }

    /// Whether there is any stretch.
    pub(crate) fn worked(&self) -> bool {
        self.agents.iter().any(|agent| agent.track.stretches > 0)
    }

    /// From the beginning of the first stretch to the end of the last one, in milliseconds.
    pub(crate) fn elapsed(&self) -> u64 {
        self.bounds.filter(|_| self.worked()).map_or(0, |(begin, end)| end - begin)
    }

    /// For how long at least one agent worked.
    pub(crate) fn working(&self) -> u64 {
        covered(self.busy.clone())
    }

    /// How many lines of all its files were not what they should.
    pub(crate) fn broken(&self) -> u64 {
        self.agents.iter().map(|agent| agent.track.broken).sum()
    }

    /// How many requests have no time, because they come before any message.
    pub(crate) fn untimed(&self) -> usize {
        self.agents.iter().map(Agent::untimed).sum()
    }

    /// What it asked the model.
    pub(crate) fn spent(&self) -> Spent {
        let mut all = Spent::default();
        self.agents.iter().for_each(|agent| all.join(&agent.spent()));
        all
    }

    /// The one that somebody used last goes first: whoever goes on today with one of last month looks for it at the top.
    pub(crate) fn newest_first(all: &mut [Self]) {
        let when = |one: &Self| Reverse(one.bounds.map(|(begin, end)| (end, begin)));
        all.sort_by(|a, b| when(a).cmp(&when(b)).then_with(|| a.id.cmp(&b.id)));
    }
}

impl Agent {
    pub(crate) fn spent(&self) -> Spent {
        let mut spent = Spent::default();
        for request in &self.track.requests {
            spent.add(&self.track.models[request.model], request.tokens);
        }
        spent
    }

    /// When it worked, from the first moment to the last one.
    pub(crate) fn bounds(&self) -> Option<Span> {
        self.track.bounds.filter(|_| self.track.stretches > 0)
    }

    /// How many of its requests come before any message, so that nobody knows how long they took.
    pub(crate) fn untimed(&self) -> usize {
        self.track.requests.iter().filter(|request| request.untimed).count()
    }

    /// How many tools it used.
    pub(crate) fn calls(&self) -> usize {
        self.track.tools.values().map(|tool| tool.calls).sum()
    }
}

/// The last folder of a path. One of Windows is also a path.
fn last(folder: &str) -> &str {
    let last = folder.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default();
    if last.is_empty() { "/" } else { last }
}

/// Reads sessions, several files at once. What could not be read is in the second list, and does not stop the rest.
pub fn read(all: &[Found]) -> (Vec<Session>, Vec<String>) {
    // First who there is in each one, because that says which tools launch agents.
    let (mut crews, mut problems) = (Vec::new(), Vec::new());
    for (crew, wrong) in each(all, crew) {
        crews.push(crew);
        problems.extend(wrong);
    }
    let mut files = Vec::new();
    for (session, crew) in crews.iter().enumerate() {
        for (agent, (_, path)) in crew.agents.iter().enumerate() {
            let size = path.as_ref().and_then(|path| path.metadata().ok()).map_or(0, |about| about.len());
            files.push((session, agent, size));
        }
    }
    // The largest first, so that nobody begins with one when all the others have ended.
    files.sort_by_key(|&(_, _, size)| Reverse(size));
    let read = each(&files, |&(session, agent, _)| {
        let crew = &crews[session];
        let whose = if agent == 0 { Whose::Main } else { Whose::Subagent };
        crew.agents[agent].1.as_ref().map(|path| Track::read(path, whose, &crew.launchers))
    });
    let mut unread = HashSet::new();
    for ((session, agent, _), track) in files.into_iter().zip(read) {
        match track {
            Some(Ok(track)) => crews[session].agents[agent].0.track = track,
            Some(Err(problem)) => {
                unread.insert(&all[session].session);
                let what = if agent == 0 { "" } else { "one of the agents of " };
                problems.push(format!("{what}session {} cannot be read: {}", all[session].session, problem.kind()));
            }
            None => problems.push(format!("of session {} only the agents are left", all[session].session)),
        }
    }
    crews.iter_mut().for_each(Crew::forget_copies);
    let mut sessions: Vec<_> = all.iter().zip(crews).map(|(found, crew)| Session::new(found, crew.known())).collect();
    // Of a session that nobody could read there is nothing to say, and that is not that nothing happened in it.
    sessions.retain(|session| session.happened() || !unread.contains(&session.id));
    (sessions, problems)
}

/// The agents of a session, before anybody reads what they did.
struct Crew {
    /// With the file of each one. The main one is the first.
    agents: Vec<(Agent, Option<PathBuf>)>,
    /// The uses of tools that launched them.
    launchers: HashSet<String>,
}

fn crew(found: &Found) -> (Crew, Vec<String>) {
    let mut problems = Vec::new();
    let mut agents = vec![(Agent { id: MAIN.to_owned(), ..Agent::default() }, found.main.clone())];
    let (files, wrong) = found.agents();
    let mut say = |what: &str, problem: io::Error| {
        problems.push(format!("{what} of session {} cannot be read: {}", found.session, problem.kind()));
    };
    wrong.into_iter().for_each(|problem| say("the agents", problem));
    for (id, path) in files {
        let agent = match about(&path.with_extension("meta.json")) {
            Ok(about) => Agent { id, ..about },
            Err(problem) => {
                if problem.kind() != io::ErrorKind::NotFound {
                    say("the name of one of the agents", problem);
                }
                Agent { id, ..Agent::default() }
            }
        };
        agents.push((agent, Some(path)));
    }
    let launchers = agents.iter().filter_map(|(agent, _)| agent.call.clone()).collect();
    (Crew { agents, launchers }, problems)
}

/// What the file next to that of an agent says of it.
fn about(path: &Path) -> io::Result<Agent> {
    if !path.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut text = Vec::new();
    std::fs::File::open(path)?.take(MOST_ABOUT).read_to_end(&mut text)?;
    let text = line::mend(&text).unwrap_or(text);
    let about: About = line::read(&text).map_err(|_| io::ErrorKind::InvalidData)?;
    Ok(Agent {
        id: String::new(),
        name: about.description.owned(),
        kind: about.agent_type.owned(),
        parent: about.parent_agent_id.owned(),
        near: about.spawn_depth.number().is_none_or(|depth| depth <= 1),
        effort: about.effort.owned(),
        call: about.tool_use_id.owned(),
        track: Track::default(),
    })
}

impl Crew {
    /// The file of a fork can begin with a copy of all that whoever launched it had said and done until then. That is not
    /// what it did, so it is read again without it.
    fn forget_copies(&mut self) {
        let mut lines: HashMap<usize, HashSet<Box<str>>> = HashMap::new();
        // They change at the end, because one that is a copy can have been copied too.
        let mut fresh = Vec::new();
        for one in 1..self.agents.len() {
            // Whoever it does not say was the main one.
            let parent = self.agents[one].0.parent.as_ref();
            let parent = parent.and_then(|id| self.agents.iter().position(|(agent, _)| agent.id == *id)).unwrap_or(0);
            let ((agent, Some(own)), (other, Some(path))) = (&self.agents[one], &self.agents[parent]) else { continue };
            // Its first answer is also of the other one: that is how it is known, and nearly no agent has any.
            let first = agent.track.requests.first();
            if parent == one
                || !other.track.requests.iter().any(|request| first.is_some_and(|one| one.id == request.id))
            {
                continue;
            }
            // One that only has the answer that launched it, with another name for the line, has nothing to forget.
            let copied = lines.entry(parent).or_insert_with(|| names(path).unwrap_or_default());
            if !agent.track.first.as_ref().is_some_and(|first| copied.contains(first)) {
                continue;
            }
            // If the file has gone since a moment ago, what was read stays.
            fresh.extend(Track::without(own, &self.launchers, copied).ok().map(|track| (one, track)));
        }
        for (one, track) in fresh {
            self.agents[one].0.track = track;
        }
    }

    /// The agents, with what the files of the others say of each one.
    fn known(self) -> Vec<Agent> {
        let mut agents: Vec<Agent> = self.agents.into_iter().map(|(agent, _)| agent).collect();
        let launched = |agent: &Agent| {
            let id = agent.id.clone();
            agent.track.launches.iter().map(move |launch| (launch.call.clone(), id.clone())).collect::<Vec<_>>()
        };
        let by: HashMap<String, String> = agents.iter().rev().flat_map(launched).collect();
        for agent in &mut agents[1..] {
            // It says it if it was another subagent. If it does not, whoever used the tool did, and if nobody finds that
            // either, it was the main one, unless it is too deep for that.
            let user = agent.call.as_ref().and_then(|call| by.get(call)).filter(|user| **user != agent.id);
            let parent = agent.parent.take().or_else(|| user.cloned());
            agent.parent = parent.or_else(|| agent.near.then(|| MAIN.to_owned()));
            if agent.track.effort.is_some() {
                agent.effort = agent.track.effort.take();
            }
        }
        agents[0].kind = Some(MAIN.to_owned());
        agents[0].effort = agents[0].track.effort.take();
        agents
    }
}

/// Does the same with all of them, several at once, and gives the answers in their order.
fn each<T: Sync, R: Send>(all: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let processors = std::thread::available_parallelism().map_or(1, usize::from);
    let threads = processors.min(MOST_THREADS).min(all.len());
    let next = AtomicUsize::new(0);
    let worker = || {
        let mut done = Vec::new();
        loop {
            let place = next.fetch_add(1, Ordering::Relaxed);
            let Some(one) = all.get(place) else { return done };
            done.push((place, work(one)));
        }
    };
    let mut done: Vec<(usize, R)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(worker)).collect();
        threads.into_iter().flat_map(|thread| thread.join().expect("whoever reads does not panic")).collect()
    });
    done.sort_unstable_by_key(|(place, _)| *place);
    done.into_iter().map(|(_, answer)| answer).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_folder_of_a_path_is_said() {
        let paths = ["/home/ana/shop", "/home/ana/shop/", "shop", "C:\\Users\\ana\\shop", "/"];
        assert_eq!(paths.map(last), ["shop", "shop", "shop", "shop", "/"]);
    }

    #[test]
    fn the_answers_come_in_the_order_of_the_questions() {
        let all: Vec<usize> = (0..1000).collect();
        assert_eq!(each(&all, |one| one * 2), all.iter().map(|one| one * 2).collect::<Vec<_>>());
        assert!(each(&[] as &[usize], |one| *one).is_empty());
    }
}
