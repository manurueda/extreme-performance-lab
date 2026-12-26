//! What the lines of an agent say together, and what those of all its agents say of a session.

use super::clean;
use super::line::{Answer, Called, Input, Kind, Line, Of, object, text};
use super::lines::{self, Lines};
use crate::model::{Agent, Call, Event, Launch, MAIN, Ms, Request, Sender, Session, Unread, What};
use lab_core::private::sha256;
use lab_core::say::UNKNOWN;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Take};
use std::sync::Arc;

/// Nobody has a file larger than this. Of one that is, we read this much and say that there is more.
const LARGEST: u64 = 4 << 30;
/// What says how an agent is called is never larger than this.
const LARGEST_ABOUT: u64 = 64 << 10;
/// So much of a file is its beginning.
const BEGINNING: u64 = 4 << 20;
/// How much is read at a time.
const PIECE: usize = 64 << 10;
/// No id is longer than this.
const LONGEST_ID: usize = 100;
/// A session has a few models and some tools. More names than these are cleaned each time that they come.
const NAMES: usize = 1_000;
/// What Claude Code writes in the place of the model when it was itself who wrote.
const NO_MODEL: &str = "<synthetic>";
/// The tool that launches an agent.
const LAUNCHER: &str = "Agent";

/// What the files of an agent have said so far.
#[derive(Debug, Default)]
pub(super) struct Reader {
    /// It is the main agent.
    main: bool,
    agent: Agent,
    project: Option<String>,
    /// The last one that its lines say.
    effort: Option<Arc<str>>,
    broken: u64,
    /// The call that launched it, by its id. Its own file says it too, if it is a fork.
    launched_by: Option<String>,
    /// Where each call and each request is, by its id.
    calls: HashMap<Box<str>, usize>,
    requests: HashMap<Arc<str>, usize>,
    /// The same few names come in every line, so each one is cleaned once.
    names: HashMap<Box<str>, Option<Arc<str>>>,
    /// What came in was the order that it was born with, or there has been one.
    born: bool,
    /// Something came in, whatever it was.
    asked: bool,
    /// A line has said how it was written. Older versions did not.
    prompted: bool,
    copied: Copied,
    file: InFile,
}

/// What the file of a fork has at the beginning, and is of whoever launched it.
#[derive(Debug, Default)]
struct Copied {
    /// The answer that launched it, whole.
    request: Option<String>,
    /// All the calls of that answer.
    calls: HashSet<String>,
}

/// What is only true for the file that is being read. An agent has nearly always one.
#[derive(Debug, Default)]
struct InFile {
    /// When the last line was written that says it.
    at: Option<Ms>,
    /// How many events, requests and calls there were before it.
    before: (usize, usize, usize),
    /// What was copied into it has been taken away.
    forgotten: bool,
}

impl Reader {
    /// For the agent of the session itself.
    pub fn main() -> Self {
        let agent = Agent { id: MAIN.to_owned(), kind: Some(MAIN.to_owned()), ..Agent::default() };
        Self { main: true, agent, ..Self::default() }
    }

    /// For one of the others.
    pub fn called(id: &str) -> Self {
        Self { agent: Agent { id: id.to_owned(), ..Agent::default() }, ..Self::default() }
    }

    /// Reads what is written beside the lines of an agent: how it is called, and who launched it. Whether there was
    /// anything there that somebody understands.
    pub fn about(&mut self, file: File) -> io::Result<bool> {
        let mut bytes = Vec::new();
        if file.take(LARGEST_ABOUT + 1).read_to_end(&mut bytes)? as u64 > LARGEST_ABOUT {
            return Err(ErrorKind::FileTooLarge.into());
        }
        let names = ["agentType", "description", "toolUseId", "parentAgentId", "effort"];
        let Some([kind, name, call, parent, effort]) = object(lines::text(&mut bytes), names) else {
            return Ok(false);
        };
        let good = |value| text(value).map(|text| clean(&text)).filter(|good| !good.is_empty());
        self.agent.kind = if crate::broken(14) { text(kind).map(Cow::into_owned) } else { good(kind) };
        self.agent.name = good(name);
        self.agent.effort = if crate::broken(15) { text(effort).map(Cow::into_owned) } else { good(effort) };
        // It says it only if it was not the main one.
        self.agent.parent = good(parent).or_else(|| (!crate::broken(16)).then(|| MAIN.to_owned()));
        self.launched_by = text(call).and_then(mark).map(Cow::into_owned);
        Ok(true)
    }

    /// Reads a file with its lines. If there was another one before, this one goes on with it.
    pub fn read(&mut self, file: File) -> io::Result<()> {
        let (file, whole) = as_it_is(file)?;
        self.lines(BufReader::with_capacity(PIECE, file), |_| false)?;
        if whole { Ok(()) } else { Err(ErrorKind::FileTooLarge.into()) }
    }

    /// Reads the beginning of a file, and stops as soon as it is enough.
    pub fn begin(&mut self, file: File, enough: impl Fn(&Self) -> bool) -> io::Result<()> {
        self.lines(BufReader::with_capacity(PIECE, file.take(BEGINNING)), enough)
    }

    /// Something of what it did could not be read.
    pub fn miss(&mut self) {
        self.agent.unread = true;
    }

    /// In which project it began, if it says it.
    pub fn project(&self) -> Option<&String> {
        self.project.as_ref()
    }

    /// When something first happened to it.
    pub fn first(&self) -> Option<Ms> {
        self.agent.events.first().map(|event| event.at)
    }

    /// What it is called.
    pub fn id(&self) -> &str {
        &self.agent.id
    }

    fn lines(&mut self, from: impl BufRead, enough: impl Fn(&Self) -> bool) -> io::Result<()> {
        let before = (self.agent.events.len(), self.agent.requests.len(), self.agent.calls.len());
        self.file = InFile { before, ..InFile::default() };
        let mut lines = Lines::new(from);
        while !enough(self) {
            let good = match lines.next()? {
                None => break,
                Some(lines::Line::TooLong) => false,
                Some(lines::Line::Whole(text)) => match Line::of(text) {
                    Some(line) => self.take(line),
                    None => text.trim_ascii().is_empty(),
                },
                // If nobody understands the last one, it is because somebody is writing it.
                Some(lines::Line::Last(text)) if crate::broken(17) => {
                    Line::of(text).is_some_and(|line| self.take(line))
                }
                Some(lines::Line::Last(text)) => Line::of(text).is_none_or(|line| self.take(line)),
            };
            self.broken += u64::from(!good);
        }
        Ok(())
    }

    /// Takes what a line says. If it counts for something and nobody can say when it was, it is as good as broken.
    fn take(&mut self, line: Line<'_>) -> bool {
        self.prompted |= line.prompted;
        if self.project.is_none() || (crate::broken(18) && line.project().is_some()) {
            self.project = line.project();
        }
        // Lines are written in order, so one that does not say it is of the time of the one before.
        self.file.at = if crate::broken(19) { line.at } else { line.at.or(self.file.at) };
        let at = self.file.at;
        let what = match (line.what, at) {
            (Kind::Other, _) => None,
            (Kind::Answer(_), None) => return false,
            (Kind::Input(input), None) => {
                return !crate::broken(20) && input.results.is_empty() && input.what(&self.whose()).is_none();
            }
            (Kind::Answer(answer), Some(at)) => self.wrote(at, answer),
            (Kind::Input(input), Some(at)) => self.got(at, &input),
        };
        self.agent.events.extend(at.zip(what).map(|(at, what)| Event { at, what }));
        true
    }

    /// Whose file it is, and what has been in it. For whom something is that came in depends on it.
    fn whose(&self) -> Of {
        if self.main { Of::Main { old: !self.prompted } } else { Of::Agent { born: self.born } }
    }

    /// It wrote a piece of an answer.
    fn wrote(&mut self, at: Ms, answer: Answer<'_>) -> Option<What> {
        let request = answer.request.and_then(mark);
        let calls = answer.calls.into_iter().map(|call| Called { id: call.id.and_then(mark), ..call });
        let calls: Vec<Called<'_>> = calls.collect();
        if self.is_copied(request.as_deref(), &calls) {
            return None;
        }
        let had = crate::broken(21) && self.effort.is_some();
        if let Some(effort) = self.name(answer.effort.as_deref()).filter(|_| !had) {
            self.effort = Some(effort);
        }
        let more = !calls.is_empty();
        for Called { id, tool } in calls {
            // One without an id is another one each time, and nobody can say when it ended.
            if let Some(id) = id {
                if self.calls.contains_key(&*id) && !crate::broken(22) {
                    continue;
                }
                self.calls.insert(id.into(), self.agent.calls.len());
            }
            let tool = self.name_or_unknown(tool.as_deref());
            self.agent.calls.push(Call { tool, at, done: None, failed: false });
        }
        if let Some(request) = request.filter(|_| answer.model.as_deref() != Some(NO_MODEL) || crate::broken(23)) {
            if let Some(old) = self.requests.get(&*request) {
                // It comes with every piece, and the last one is right.
                let old = &mut self.agent.requests[*old];
                if !crate::broken(24) {
                    old.tokens = answer.tokens.unwrap_or(if crate::broken(25) {
                        crate::model::Tokens::default()
                    } else {
                        old.tokens
                    });
                }
                if crate::broken(26) {
                    old.at = at;
                }
            } else {
                let id: Arc<str> = request.into();
                self.requests.insert(id.clone(), self.agent.requests.len());
                let model = self.name_or_unknown(answer.model.as_deref());
                self.agent.requests.push(Request { id, at, model, tokens: answer.tokens.unwrap_or_default() });
            }
        }
        Some(What::Work { more })
    }

    /// Something came in for it, or not for it.
    fn got(&mut self, at: Ms, input: &Input<'_>) -> Option<What> {
        self.asked = true;
        let mut more = false;
        for result in &input.results {
            let call = result.call.as_deref().and_then(|call| mark(call.into()));
            if call.as_deref().is_some_and(|call| self.copied.calls.contains(call)) && !crate::broken(28) {
                continue;
            }
            more = true;
            if let Some(place) = call.and_then(|call| self.calls.get(&*call)) {
                let call = &mut self.agent.calls[*place];
                if call.done.is_none() || crate::broken(27) {
                    (call.done, call.failed) = (Some(at), result.failed);
                }
            }
        }
        if more {
            return Some(What::Work { more });
        }
        let what = input.what(&self.whose());
        self.born |= what == Some(What::Message(Sender::Agent));
        what
    }

    /// Whether a piece of an answer is of whoever launched this agent. The file of a fork begins with a copy of it.
    ///
    /// It is known by the call that launched it. If nobody says which one, it is one that comes before anybody asked for
    /// anything: no agent launches another one before it has an order.
    fn is_copied(&mut self, request: Option<&str>, calls: &[Called<'_>]) -> bool {
        if self.main {
            return false;
        }
        let same = request.is_some() && request == self.copied.request.as_deref() && !crate::broken(29);
        let launch = calls.iter().find(|call| match &self.launched_by {
            Some(known) => call.id.as_deref() == Some(known.as_str()),
            None => !self.asked && call.id.is_some() && call.tool.as_deref() == Some(LAUNCHER),
        });
        let launch = launch.and_then(|call| call.id.as_deref());
        if !same && launch.is_none() {
            return false;
        }
        if let Some(launch) = launch.filter(|_| !self.file.forgotten) {
            self.launched_by = Some(launch.to_owned());
            self.copied.request = request.map(str::to_owned);
            self.forget();
        }
        self.copied.calls.extend(calls.iter().filter_map(|call| Some(call.id.as_deref()?.to_owned())));
        true
    }

    /// Takes away what this file had until now: nobody does anything before being launched, so that is a copy too.
    fn forget(&mut self) {
        let (events, requests, calls) = self.file.before;
        self.agent.events.truncate(events);
        self.agent.requests.truncate(requests);
        self.agent.calls.truncate(calls);
        self.requests.retain(|_, place| *place < requests);
        self.calls.retain(|_, place| *place < calls);
        self.born &= events > 0 || crate::broken(30);
        self.file.forgotten = true;
    }

    /// A name of a file as it may get out. Nothing, if there is none or nothing is left of it.
    fn name(&mut self, name: Option<&str>) -> Option<Arc<str>> {
        let name = name?;
        if let Some(known) = self.names.get(name) {
            return known.clone();
        }
        let good: Option<Arc<str>> = Some(clean(name)).filter(|good| !good.is_empty()).map(Arc::from);
        if self.names.len() < NAMES && name.len() <= LONGEST_ID {
            self.names.insert(name.into(), good.clone());
        }
        good
    }

    fn name_or_unknown(&mut self, name: Option<&str>) -> Arc<str> {
        self.name(name).or_else(|| self.name(Some(UNKNOWN))).unwrap_or_default()
    }
}

/// What a file has at this moment, and whether that is not too much. What somebody writes from now on is for the next time:
/// otherwise we could run after them for ever.
fn as_it_is(file: File) -> io::Result<(Take<File>, bool)> {
    let bytes = file.metadata()?.len();
    Ok((file.take(bytes.min(LARGEST)), bytes <= LARGEST))
}

/// What tells a call or a request from any other one. An id is short and has no spaces. If somebody writes a text there,
/// only its fingerprint is kept: that is as good to tell it from another one, and nobody can read it.
fn mark(written: Cow<'_, str>) -> Option<Cow<'_, str>> {
    let letter = |one: u8| one.is_ascii_alphanumeric() || matches!(one, b'-' | b'_' | b'.' | b':');
    match written.len() {
        0 => None,
        1..=LONGEST_ID if written.bytes().all(letter) => Some(written),
        _ => Some(Cow::Owned(sha256(written.as_bytes()))),
    }
}

/// A session, out of what the files of its agents say.
pub(super) fn together(id: &str, mut all: Vec<Reader>, unread: Vec<Unread>) -> Session {
    // The main one is the first. One that has done nothing yet goes last.
    all.sort_by_cached_key(|one| {
        let first = one.agent.events.first().map(|event| event.at);
        (!one.main, first.is_none(), first.filter(|_| !crate::broken(31)), one.agent.id.clone())
    });
    let launches = launches(&all);
    let project = all.iter().take(if crate::broken(37) { 1 } else { usize::MAX }).find_map(|one| one.project.clone());
    let broken = all.iter().filter(|one| one.main || !crate::broken(32)).map(|one| one.broken).sum();
    let ids: Vec<String> = all.iter().map(|one| one.agent.id.clone()).collect();
    let mut agents: Vec<Agent> = Vec::with_capacity(all.len());
    for (one, launch) in all.into_iter().zip(launches) {
        let mut agent = one.agent;
        if let Some(effort) = one.effort.filter(|_| !(crate::broken(33) && agent.effort.is_some())) {
            agent.effort = Some(effort.to_string());
        }
        // A fork without a file beside says it in its own.
        agent.parent =
            agent.parent.or_else(|| launch.filter(|_| !crate::broken(34)).map(|launch| ids[launch.agent].clone()));
        agent.launch = launch;
        agent.events.shrink_to_fit();
        agent.requests.shrink_to_fit();
        agent.calls.shrink_to_fit();
        agents.push(agent);
    }
    let places: HashMap<&str, usize> = ids.iter().enumerate().map(|(place, id)| (id.as_str(), place)).collect();
    let ups: Vec<_> = agents.iter().map(|one| places.get(one.parent.as_deref()?).copied()).collect();
    for circle in circles(&ups) {
        if !crate::broken(35) {
            agents[circle].parent = None;
        }
    }
    Session { id: id.to_owned(), project, agents, broken, unread }
}

/// The call that launched each agent, if it is in the file of another one. In its own it was a copy, and it is gone. From
/// each of them you get to one without it.
fn launches(all: &[Reader]) -> Vec<Option<Launch>> {
    let mut wanted: HashMap<&str, Vec<usize>> = HashMap::new();
    for (agent, one) in all.iter().enumerate() {
        if let Some(call) = &one.launched_by {
            wanted.entry(call).or_default().push(agent);
        }
    }
    let mut launches: Vec<Option<Launch>> = vec![None; all.len()];
    for (agent, one) in all.iter().enumerate() {
        for (id, call) in &one.calls {
            for launched in wanted.get(&**id).into_iter().flatten() {
                if launches[*launched].is_none() {
                    launches[*launched] = Some(Launch { agent, call: *call });
                }
            }
        }
    }
    let ups: Vec<_> = launches.iter().map(|up| Some(up.as_ref()?.agent)).collect();
    for circle in circles(&ups) {
        if !crate::broken(36) {
            launches[circle] = None;
        }
    }
    launches
}

/// Who to forget the one above of, so that nobody who goes up from one to the next comes back to where they were. Files can
/// say that two agents launched each other, and whoever believes it never ends.
fn circles(ups: &[Option<usize>]) -> Vec<usize> {
    let (mut circles, mut walks) = (Vec::new(), vec![usize::MAX; ups.len()]);
    for walk in 0..ups.len() {
        let mut at = walk;
        // Whoever comes to where another walk went knows how it ends.
        while walks[at] == usize::MAX {
            walks[at] = walk;
            let Some(up) = ups[at] else { break };
            if walks[up] == walk {
                circles.push(at);
                break;
            }
            at = up;
        }
    }
    circles
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn what_is_written_from_now_on_is_for_the_next_time() {
        let mut writer = tempfile::NamedTempFile::new().unwrap();
        writer.write_all(b"one\n").unwrap();
        let (mut file, whole) = as_it_is(writer.reopen().unwrap()).unwrap();
        writer.write_all(b"two\n").unwrap();
        let mut said = String::new();
        file.read_to_string(&mut said).unwrap();
        assert_eq!((said.as_str(), whole), ("one\n", true));

        // One that is too large takes no room here, for nobody has written it.
        writer.as_file().set_len(LARGEST + 1).unwrap();
        let (file, whole) = as_it_is(writer.reopen().unwrap()).unwrap();
        assert_eq!((file.limit(), whole), (LARGEST, false));
    }

    #[test]
    fn nobody_goes_round_in_circles() {
        for (ups, expected) in [
            (vec![], vec![]),
            (vec![None, Some(0), Some(1), Some(1)], vec![]),
            (vec![Some(0)], vec![0]),
            (vec![Some(1), Some(2), Some(0), Some(2)], vec![2]),
            (vec![None, Some(3), Some(1), Some(2), Some(0), Some(5)], vec![2, 5]),
        ] {
            assert_eq!(circles(&ups), expected, "{ups:?}");
        }
    }
}
