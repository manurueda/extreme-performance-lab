//! What one file says that its agent did: when it worked, what it asked the model and which tools it used.
//!
//! It is read line by line, and only times, sizes and names stay. An agent works from a message for it until its last
//! line before the next one. If the clock goes back between two lines, what was before and what comes after are two
//! pieces of time, so nothing lasts less than nothing and what was worked on both sides counts.

use crate::line::{self, Bad, Line, Message, Opening, Usage};
use crate::money::Tokens;
use lab_trace::{Span, union};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;

/// The longest line that we read. The longest ones that somebody has seen are of 5 MB. A longer one counts as broken.
const LONGEST: u64 = 32 << 20;
/// A line that is longer than this gives its memory back when it has been read.
const LONG: usize = 4 << 20;
/// In how many folders a session can have worked, for us to choose its project from them.
const MOST_FOLDERS: usize = 64;
/// How Claude Code calls the tool that launches an agent: now, and before.
const LAUNCHERS: [&str; 2] = ["Agent", "Task"];
/// The model of the messages that Claude Code writes itself, such as its errors.
const NOBODY: &str = "<synthetic>";
/// The model of an answer that does not say it.
const UNKNOWN: &str = "unknown";

/// Whose file it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Whose {
    /// Of the agent that talks with the person.
    Main,
    /// Of one that another one launched.
    Subagent,
}

/// A request to the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Request {
    /// The name of its answer, which is the same in each copy of it.
    pub id: Box<str>,
    /// When its answer began to be written down.
    pub at: Option<u64>,
    /// Its place in [`Track::models`].
    pub model: usize,
    pub tokens: Tokens,
    /// After how many messages of the person it came. Only in the main file.
    pub round: usize,
    /// Whether it came before any message, so nobody knows how long it took.
    pub untimed: bool,
}

/// How often a tool was used, and when.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Tool {
    pub calls: usize,
    pub failed: usize,
    pub unfinished: usize,
    /// From the use to the result, of each call that has both.
    pub spans: Vec<Span>,
}

/// The use of a tool that launches an agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Launch {
    pub call: String,
    pub begin: u64,
    /// When it was answered. If nobody did, when the next message came, or nothing if none did either.
    pub end: Option<u64>,
}

/// What one agent did. Times are milliseconds since 1970.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Track {
    /// The name of its first line, to know whether the file begins with a copy of another one.
    pub first: Option<Box<str>>,
    /// The folders where it was, in order.
    pub folders: Vec<String>,
    /// When the person said something. Only in the main file.
    pub rounds: Vec<u64>,
    pub stretches: usize,
    /// When it worked, without anything twice.
    pub spans: Vec<Span>,
    /// When its first stretch begins and the last one ends. Without stretches, the first and the last message or answer.
    pub bounds: Option<Span>,
    /// While it only waited for tools and one of them launched an agent.
    pub held: Vec<Span>,
    pub launches: Vec<Launch>,
    pub requests: Vec<Request>,
    pub models: Vec<String>,
    pub tools: BTreeMap<String, Tool>,
    pub effort: Option<String>,
    pub broken: u64,
}

impl Track {
    /// Reads a file. `launchers` are the calls that are known to have launched an agent.
    pub fn read(path: &Path, whose: Whose, launchers: &HashSet<String>) -> io::Result<Self> {
        Self::of(open(path)?, Reader::new(whose, launchers))
    }

    /// The same for a subagent whose file begins with lines of another one: these are not its own.
    pub fn without(path: &Path, launchers: &HashSet<String>, copied: &HashSet<Box<str>>) -> io::Result<Self> {
        Self::of(open(path)?, Reader { copied: Some(copied), ..Reader::new(Whose::Subagent, launchers) })
    }

    fn of(from: impl BufRead, mut reader: Reader<'_>) -> io::Result<Self> {
        let broken = lines(from, |line| reader.line(line))?;
        Ok(Self { broken, ..reader.finish() })
    }
}

/// The names of all the lines of a file, to know which ones another file has copied.
pub(crate) fn names(path: &Path) -> io::Result<HashSet<Box<str>>> {
    let mut all = HashSet::new();
    lines(open(path)?, |line| all.extend(line.uuid.text().map(<Box<str>>::from)))?;
    Ok(all)
}

fn open(path: &Path) -> io::Result<impl BufRead> {
    // Opening a pipe would wait for ever.
    if !path.metadata()?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "it is not a file"));
    }
    Ok(BufReader::with_capacity(1 << 18, File::open(path)?))
}

/// Does this with each line, and says how many were broken.
fn lines(mut from: impl BufRead, mut act: impl FnMut(&Line<'_>)) -> io::Result<u64> {
    let mut read = |text: &[u8]| line::read::<Line>(text).map(|line| act(&line));
    let mut text = Vec::new();
    let mut broken = 0;
    loop {
        text.clear();
        if text.capacity() > LONG {
            text.shrink_to(LONG);
        }
        if from.by_ref().take(LONGEST).read_until(b'\n', &mut text)? == 0 {
            return Ok(broken);
        }
        let ended = text.ends_with(b"\n");
        if !ended && text.len() as u64 == LONGEST {
            from.skip_until(b'\n')?;
            broken += 1;
            continue;
        }
        if text.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        match read(&text).or_else(|bad| line::mend(&text).map_or(Err(bad), |text| read(&text))) {
            Ok(()) => {}
            // Whoever writes it has not finished.
            Err(Bad::Half) if !ended => {}
            Err(_) => broken += 1,
        }
    }
}

/// What the agent is doing, as far as its lines say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Now {
    /// Nobody has said anything to it yet.
    Nothing,
    /// It has a message, and has not done anything about it.
    Asked(u64),
    /// It has worked from one moment to the other, and may go on.
    Working(Span),
}

/// A use of a tool that has no result yet.
struct Open {
    tool: String,
    begin: Option<u64>,
    /// Its place in [`Track::launches`].
    launch: Option<usize>,
}

struct Reader<'a> {
    whose: Whose,
    launchers: &'a HashSet<String>,
    /// The names of lines that are of another file.
    copied: Option<&'a HashSet<Box<str>>>,
    track: Track,
    now: Now,
    /// The first and the last moment of all, with stretches or without.
    seen: Option<Span>,
    /// The place of each request, by its name.
    requests: HashMap<Box<str>, usize>,
    open: HashMap<String, Open>,
    /// How many of those have launched an agent.
    launched: usize,
}

impl<'a> Reader<'a> {
    fn new(whose: Whose, launchers: &'a HashSet<String>) -> Self {
        Self {
            whose,
            launchers,
            copied: None,
            track: Track::default(),
            now: Now::Nothing,
            seen: None,
            requests: HashMap::new(),
            open: HashMap::new(),
            launched: 0,
        }
    }

    fn line(&mut self, line: &Line<'_>) {
        if let Some(name) = line.uuid.text() {
            if self.copied.is_some_and(|copied| copied.contains(name)) {
                return;
            }
            self.track.first.get_or_insert_with(|| name.into());
        }
        if let Some(folder) = line.cwd.text()
            && self.track.folders.len() < MOST_FOLDERS
            && self.track.folders.last().is_none_or(|last| last != folder)
            && !self.track.folders.iter().any(|one| one == folder)
        {
            self.track.folders.push(folder.to_owned());
        }
        let at = line.timestamp.text().and_then(moment);
        let content = &line.message.0.content;
        match line.kind.text() {
            Some("assistant") => self.answer(line, at),
            // The task of a fork comes behind the results that whoever launched it was waiting for. They are of that one,
            // and so are the calls before them.
            Some("user") if !content.results.is_empty() && self.unborn() && content.opening != Opening::Nothing => {
                self.track.tools.clear();
                self.track.launches.clear();
                self.open.clear();
                self.launched = 0;
                self.message(line, at);
            }
            Some("user") if !content.results.is_empty() => self.results(&line.message.0, at),
            Some("user") => self.message(line, at),
            _ => {}
        }
    }

    /// Whether it is a subagent that nobody has asked anything yet.
    fn unborn(&self) -> bool {
        self.whose == Whose::Subagent && self.now == Now::Nothing
    }

    /// Something that comes in and is not the result of a tool. Most of it is for nobody.
    fn message(&mut self, line: &Line<'_>, at: Option<u64>) {
        let content = &line.message.0.content;
        let origin = &line.origin.0.kind;
        let peer = origin.is("peer");
        let stopped = content.list && content.opening == Opening::Interrupted;
        if stopped || line.is_compact_summary.yes() {
            return;
        }
        let source = line.prompt_source.text();
        let command = source.is_none() && content.opening == Opening::Command;
        // What a person types, leaves in the queue or accepts of what is suggested, and what a program asks. What Claude
        // Code says itself is of the system.
        let typed = source.is_some_and(|source| source != "system");
        // A skill with a slash does not say its source, and neither does all that comes from outside.
        let asked = source.is_none()
            && !command
            && (content.opening == Opening::Skill
                || origin.is("human")
                || matches!(line.turn_origin.text(), Some("human" | "sdk")));
        let notice = origin.is("task-notification");
        // It goes on by itself: somebody asked it to look again after a while, or it waited until a limit had gone.
        let by_itself = matches!(line.turn_origin.text(), Some("scheduled" | "auto_continuation"));
        let wakes = origin.is("auto-continuation") || (source == Some("system") && by_itself);
        let person = self.whose == Whose::Main && (typed || asked) && !peer && !notice && !wakes && !line.is_meta.yes();
        let for_it = match self.whose {
            Whose::Main => person || peer || wakes || (notice && !line.is_meta.yes()),
            Whose::Subagent => {
                let words = content.opening != Opening::Nothing;
                peer || notice || typed || (words && (self.unborn() || (line.is_meta.yes() && !command)))
            }
        };
        let Some(at) = at.filter(|_| for_it) else { return };
        if person {
            self.track.rounds.push(at);
        }
        self.stop();
        self.now = Now::Asked(at);
        self.see(at);
        // If nobody answers what it has launched, it does not wait for that any more.
        for launch in self.open.values().filter_map(|one| one.launch) {
            self.track.launches[launch].end.get_or_insert(at);
        }
    }

    /// The end of a stretch, if there was one.
    fn stop(&mut self) {
        if let Now::Working(span) = self.now {
            self.track.spans.push(span);
        }
    }

    fn see(&mut self, at: u64) {
        self.seen = Some(self.seen.map_or((at, at), |(first, last)| (first.min(at), last.max(at))));
    }

    /// The agent has done something at this moment. The answer is since when it had done nothing, in the same stretch.
    fn work(&mut self, at: u64) -> Option<u64> {
        self.see(at);
        let (begin, last) = match self.now {
            Now::Nothing => return None,
            Now::Asked(begin) => {
                self.track.stretches += 1;
                self.bound((begin, begin));
                (begin, begin)
            }
            Now::Working(span) => span,
        };
        self.bound((at, at));
        if at < last {
            self.track.spans.push((begin, last));
            self.now = Now::Working((at, at));
            return None;
        }
        self.now = Now::Working((begin, at));
        Some(last)
    }

    fn bound(&mut self, (begin, end): Span) {
        let bounds = self.track.bounds.get_or_insert((begin, end));
        *bounds = (bounds.0.min(begin), bounds.1.max(end));
    }

    /// A piece of an answer of the model.
    fn answer(&mut self, line: &Line<'_>, at: Option<u64>) {
        if let Some(at) = at {
            self.work(at);
        }
        if let Some(effort) = line.effort.text()
            && self.track.effort.as_deref() != Some(effort)
        {
            self.track.effort = Some(effort.to_owned());
        }
        let message = &line.message.0;
        for one in &message.content.uses {
            self.call(one.id.text(), one.name.text().unwrap_or(UNKNOWN), at);
        }
        let model = message.model.text();
        // Without a name for the answer nobody knows which lines are of the same one, so each one that says its tokens counts.
        let id = message.id.text().or_else(|| line.uuid.text().filter(|_| message.usage.is_some()));
        if let Some(id) = id.filter(|_| model != Some(NOBODY)) {
            self.request(id, model.unwrap_or(UNKNOWN), message.usage.as_ref().map(|usage| &usage.0), at);
        }
    }

    fn request(&mut self, id: &str, model: &str, usage: Option<&Usage<'_>>, at: Option<u64>) {
        let place = self.track.models.iter().position(|one| one == model).unwrap_or_else(|| {
            self.track.models.push(model.to_owned());
            self.track.models.len() - 1
        });
        let next = self.track.requests.len();
        let known = self.requests.get(id).copied().unwrap_or(next);
        if known == next {
            self.requests.insert(id.into(), next);
            let round = self.track.rounds.len();
            // Its name goes back to it at the end, so that it is in memory only once.
            let untimed = self.now == Now::Nothing;
            let request = Request { id: "".into(), at, model: place, tokens: Tokens::default(), round, untimed };
            self.track.requests.push(request);
        }
        let request = &mut self.track.requests[known];
        request.model = place;
        if let Some(usage) = usage {
            request.tokens = Tokens::of(usage);
        }
    }

    /// The use of a tool begins.
    fn call(&mut self, id: Option<&str>, name: &str, at: Option<u64>) {
        if id.is_some_and(|id| self.open.contains_key(id)) {
            return;
        }
        let tool = self.track.tools.entry(name.to_owned()).or_default();
        tool.calls += 1;
        tool.unfinished += 1;
        let Some(id) = id else { return };
        let launches = LAUNCHERS.contains(&name) || self.launchers.contains(id);
        let launch = at.filter(|_| launches).map(|begin| {
            self.track.launches.push(Launch { call: id.to_owned(), begin, end: None });
            self.launched += 1;
            self.track.launches.len() - 1
        });
        self.open.insert(id.to_owned(), Open { tool: name.to_owned(), begin: at, launch });
    }

    /// Tools have answered.
    fn results(&mut self, message: &Message<'_>, at: Option<u64>) {
        let since = at.and_then(|at| self.work(at));
        if let (Some(since), Some(at)) = (since, at)
            && self.launched > 0
        {
            self.track.held.push((since, at));
        }
        for result in &message.content.results {
            let Some(open) = result.id.text().and_then(|id| self.open.remove(id)) else { continue };
            let tool = self.track.tools.get_mut(&open.tool).expect("whoever opened it put it there");
            tool.unfinished -= 1;
            tool.failed += usize::from(result.failed);
            if let (Some(begin), Some(at)) = (open.begin, at) {
                tool.spans.push((begin, at.max(begin)));
            }
            if let Some(launch) = open.launch {
                self.launched -= 1;
                self.track.launches[launch].end = at;
            }
        }
    }

    fn finish(mut self) -> Track {
        self.stop();
        for (id, place) in self.requests {
            self.track.requests[place].id = id;
        }
        self.track.spans = union(self.track.spans);
        self.track.held = union(self.track.held);
        self.track.bounds = self.track.bounds.or(self.seen);
        self.track
    }
}

/// Milliseconds since 1970. What was before is then.
fn moment(text: &str) -> Option<u64> {
    let time: jiff::Timestamp = text.parse().ok()?;
    Some(u64::try_from(time.as_millisecond()).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &[u8]) -> Track {
        Track::of(text, Reader::new(Whose::Main, &HashSet::new())).unwrap()
    }

    #[test]
    fn a_line_without_an_end_does_not_fill_the_memory() {
        let mut text = br#"{"type":"user","message":{"content":""#.to_vec();
        text.resize(LONGEST as usize + 100, b'x');
        text.extend(b"\"}}\n{\"type\":\"assistant\",\"message\":{\"id\":\"m\",\"model\":\"a\"}}\n");
        let track = read(&text);
        assert_eq!((track.broken, track.requests.len()), (1, 1));
    }

    #[test]
    fn what_comes_before_any_message_has_no_time() {
        let answer = r#"{"type":"assistant","timestamp":"2026-12-01T10:00:00Z","message":{"id":"m","model":"a"}}"#;
        let track = read(answer.as_bytes());
        assert_eq!((track.requests[0].untimed, track.stretches, track.spans.len()), (true, 0, 0));
        // And yet somebody can say when that was.
        let at = 1_796_119_200_000;
        assert_eq!((track.bounds, track.requests[0].at), (Some((at, at)), Some(at)));
    }

    #[test]
    fn a_moment_is_read_as_it_is_written() {
        assert_eq!(moment("2026-12-01T10:00:00.123Z"), Some(1_796_119_200_123));
        assert_eq!(moment("1950-01-01T00:00:00Z"), Some(0));
        assert_eq!(moment("yesterday"), None);
    }
}
