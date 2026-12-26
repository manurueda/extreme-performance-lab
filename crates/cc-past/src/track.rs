//! What one file says that its agent did: when it worked, what it asked the model and which tools it used.
//!
//! It is read line by line, and only times, sizes and names stay. An agent works from a message for it until its last
//! line before the next one. If the clock goes back between two lines, what was before and what comes after are two
//! pieces of time, so nothing lasts less than nothing and what was worked on both sides counts.
//!
//! It makes no events of `lab-core`, though there is a source for transcripts: those are of a run of the lab, with a
//! machine and a clock that does not go back, and a session that somebody has had has neither.

use crate::line::{self, Bad, Line, Message, Opening, Usage};
use crate::money::Tokens;
use crate::when;
use lab_core::claude::LAUNCHERS;
use lab_core::say::UNKNOWN;
use lab_trace::{Span, union};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The longest line that we read. The longest ones that somebody has seen are of 5 MB. A longer one counts as broken.
const LONGEST: u64 = 32 << 20;
/// A line that is longer than this gives its memory back when it has been read, and only one is read at once.
const LONG: usize = 4 << 20;
/// Whoever reads a line that is [`LONG`] has this until then.
static ALONE: Mutex<()> = Mutex::new(());
/// In how many folders a session can have worked, for us to choose its project from them.
const MOST_FOLDERS: usize = 64;
/// The model of the messages that Claude Code writes itself, such as its errors.
const NOBODY: &str = "<synthetic>";
/// The longest name that a tool can have.
const LONGEST_NAME: usize = 128;

/// Whose file it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Whose {
    /// Of the agent that talks with the person.
    Main,
    /// Of one that another one launched.
    Subagent,
}

/// Which lines there are in a file, each one as a fingerprint of its name and of what we look at in it.
pub(crate) type Lines = HashSet<u64>;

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
    /// How often what was before was summed up, because it did not fit any more or somebody asked for it. The request for
    /// that is in no line.
    pub summaries: u64,
    /// Requests that came before any message, so nobody knows how long they took.
    pub adrift: usize,
}

impl Track {
    /// Reads a file, and says which lines it has. `launchers` are the calls that are known to have launched an agent, and
    /// `copied` the lines of the main agent: whoever begins with a copy of them has not done that.
    pub fn read(path: &Path, whose: Whose, launchers: &HashSet<String>, copied: &Lines) -> io::Result<(Self, Lines)> {
        // Opening a pipe would wait for ever.
        if !path.metadata()?.is_file() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "it is not a file"));
        }
        Self::of(BufReader::with_capacity(1 << 18, File::open(path)?), whose, launchers, copied)
    }

    fn of(
        mut from: impl BufRead,
        whose: Whose,
        launchers: &HashSet<String>,
        copied: &Lines,
    ) -> io::Result<(Self, Lines)> {
        let mut reader = Reader::new(whose, launchers, copied);
        let mut text = Vec::new();
        let mut alone: Option<MutexGuard<'_, ()>> = None;
        loop {
            text.clear();
            if text.capacity() > LONG {
                text.shrink_to(LONG);
            }
            drop(alone.take());
            if from.by_ref().take(LONG as u64).read_until(b'\n', &mut text)? == 0 {
                break;
            }
            if text.len() == LONG && !text.ends_with(b"\n") {
                alone = Some(ALONE.lock().unwrap_or_else(PoisonError::into_inner));
                from.by_ref().take(LONGEST - LONG as u64).read_until(b'\n', &mut text)?;
            }
            let ended = text.ends_with(b"\n");
            if !ended && text.len() as u64 == LONGEST {
                from.skip_until(b'\n')?;
                reader.track.broken += 1;
                continue;
            }
            if text.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let mut read = line::read::<Line>(&text).map(|line| reader.line(&line));
            if read == Err(Bad::Broken) && line::mend(&mut text) {
                read = line::read::<Line>(&text).map(|line| reader.line(&line));
            }
            match read {
                Ok(()) => {}
                // Whoever writes it has not finished.
                Err(Bad::Half) if !ended => {}
                Err(_) => reader.track.broken += 1,
            }
        }
        Ok(reader.finish())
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
    track: Track,
    copied: &'a Lines,
    /// The lines that have been read. The same one twice in a file is one.
    lines: Lines,
    now: Now,
    /// When the person ran something by hand, if nothing has come after that. If the model answers, it was a message.
    by_hand: Option<u64>,
    /// The first and the last moment of all, with stretches or without.
    seen: Option<Span>,
    /// The place of each request, by its name.
    requests: HashMap<Box<str>, usize>,
    open: HashMap<String, Open>,
    /// How many of those have launched an agent.
    launched: usize,
}

impl<'a> Reader<'a> {
    fn new(whose: Whose, launchers: &'a HashSet<String>, copied: &'a Lines) -> Self {
        Self {
            whose,
            launchers,
            track: Track::default(),
            copied,
            lines: Lines::new(),
            now: Now::Nothing,
            by_hand: None,
            seen: None,
            requests: HashMap::new(),
            open: HashMap::new(),
            launched: 0,
        }
    }

    fn line(&mut self, line: &Line<'_>) {
        if let Some(name) = fingerprint(line)
            && (self.copied.contains(&name) || !self.lines.insert(name))
        {
            return;
        }
        if let Some(folder) = line.cwd.text()
            && self.track.folders.len() < MOST_FOLDERS
            && self.track.folders.last().is_none_or(|last| last != folder)
            && !self.track.folders.iter().any(|one| one == folder)
        {
            self.track.folders.push(folder.to_owned());
        }
        let at = line.timestamp.text().and_then(moment);
        match line.kind.text() {
            Some("assistant") => self.answer(line, at),
            Some("user") if !line.message.0.content.results.is_empty() => self.results(&line.message.0, at),
            Some("user") => self.message(line, at),
            _ => {}
        }
    }

    /// Something that comes in and is not the result of a tool. Most of it is for nobody.
    fn message(&mut self, line: &Line<'_>, at: Option<u64>) {
        let content = &line.message.0.content;
        let origin = &line.origin.0.kind;
        let peer = origin.is("peer");
        if line.is_compact_summary.yes() {
            self.track.summaries += 1;
            return;
        }
        if content.list && content.opening == Opening::Interrupted {
            return;
        }
        let source = line.prompt_source.text();
        let asked = self.whose == Whose::Main && source.is_none() && content.opening == Opening::Asked;
        let typed = asked || matches!(source, Some("typed" | "queued" | "sdk" | "suggestion_accepted"));
        let notice = source == Some("system") && origin.is("task-notification");
        let person = self.whose == Whose::Main && typed && !peer && !line.is_meta.yes();
        if self.whose == Whose::Main && source.is_none() && content.opening == Opening::ByHand {
            self.by_hand = at;
            return;
        }
        let for_it = match self.whose {
            Whose::Main => person || peer || (notice && !line.is_meta.yes()),
            Whose::Subagent => {
                let words = content.opening != Opening::Nothing;
                let command = source.is_none() && content.opening == Opening::Command;
                let born = self.now == Now::Nothing;
                peer || notice || typed || (words && (born || (line.is_meta.yes() && !command)))
            }
        };
        if let Some(at) = at.filter(|_| for_it) {
            self.begin(at, person);
        }
    }

    /// A message for it, of the person or of somebody else.
    fn begin(&mut self, at: u64, person: bool) {
        self.by_hand = None;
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
            if let Some(asked) = self.by_hand {
                self.begin(asked, true);
            }
            self.work(at);
        }
        if let Some(effort) = line.effort.text()
            && self.track.effort.as_deref() != Some(effort)
        {
            self.track.effort = Some(effort.to_owned());
        }
        let message = &line.message.0;
        for one in &message.content.uses {
            self.call(one.id.text(), proper(one.name.text().unwrap_or_default()), at);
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
            let request = Request { id: "".into(), at, model: place, tokens: Tokens::default(), round };
            self.track.requests.push(request);
            self.track.adrift += usize::from(self.now == Now::Nothing);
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
        // It was in the middle of something, so it goes on with that.
        self.by_hand = None;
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

    fn finish(mut self) -> (Track, Lines) {
        self.stop();
        for (id, place) in self.requests {
            self.track.requests[place].id = id;
        }
        self.track.spans = union(self.track.spans);
        self.track.held = union(self.track.held);
        self.track.bounds = self.track.bounds.or(self.seen);
        (self.track, self.lines)
    }
}

fn moment(text: &str) -> Option<u64> {
    text.parse().ok().map(when::ms)
}

/// What tells a message or a piece of an answer from any other, and is the same in a copy. A name alone is not enough: if two
/// lines have it and say different things, both are there.
fn fingerprint(line: &Line<'_>) -> Option<u64> {
    let kind = line.kind.text().filter(|kind| matches!(*kind, "assistant" | "user"))?;
    let message = &line.message.0;
    let mut name = DefaultHasher::new();
    (kind, line.uuid.text()?, line.timestamp.text(), line.prompt_source.text(), message.id.text()).hash(&mut name);
    message.content.uses.iter().for_each(|one| one.id.text().hash(&mut name));
    message.content.results.iter().for_each(|one| one.id.text().hash(&mut name));
    Some(name.finish())
}

/// What a tool is called, if that can be the name of one. When a model writes a call wrong, what it asked for can be
/// where the name should be, and that is something that was said.
fn proper(name: &str) -> &str {
    let good = |one: u8| one.is_ascii_alphanumeric() || matches!(one, b'_' | b'-');
    if (1..=LONGEST_NAME).contains(&name.len()) && name.bytes().all(good) { name } else { UNKNOWN }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &[u8]) -> Track {
        Track::of(text, Whose::Main, &HashSet::new(), &Lines::new()).unwrap().0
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
    fn a_long_line_is_read_whole_and_so_is_the_next_one() {
        let long = "x".repeat(LONG + 100);
        let lines = [("m1", &*long), ("m2", ""), ("m3", &*"x".repeat(LONG))].map(|(id, text)| {
            format!(
                "{{\"type\":\"assistant\",\"message\":{{\"content\":[{{\"type\":\"text\",\"text\":\"{text}\"}}],\"id\":\"{id}\"}}}}\n"
            )
        });
        let track = read(lines.concat().as_bytes());
        assert_eq!((track.broken, track.requests.len()), (0, 3));
    }

    #[test]
    fn what_comes_before_any_message_has_no_time() {
        let answer = r#"{"type":"assistant","timestamp":"2026-12-01T10:00:00Z","message":{"id":"m","model":"a"}}"#;
        let track = read(answer.as_bytes());
        assert_eq!((track.adrift, track.stretches, track.spans.len()), (1, 0, 0));
        // And yet somebody can say when that was.
        let at = 1_796_119_200_000;
        assert_eq!((track.bounds, track.requests[0].at), (Some((at, at)), Some(at)));
    }

    #[test]
    fn what_cannot_be_the_name_of_a_tool_is_not_said() {
        for name in ["Bash", "mcp__acme__look-up_2", &"x".repeat(LONGEST_NAME)] {
            assert_eq!(proper(name), name);
        }
        for said in ["", "Task\" prompt=\"look", "two words", "año", "/home/ana", &"x".repeat(LONGEST_NAME + 1)] {
            assert_eq!(proper(said), UNKNOWN, "{said}");
        }
    }

    #[test]
    fn a_moment_is_read_as_it_is_written() {
        assert_eq!(moment("2026-12-01T10:00:00.123Z"), Some(1_796_119_200_123));
        assert_eq!(moment("1950-01-01T00:00:00Z"), Some(0));
        assert_eq!(moment("yesterday"), None);
    }
}
