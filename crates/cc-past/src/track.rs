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
/// The longest name that a tool or a model can have.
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
    /// A fingerprint of the name of its answer, which is the same in each copy of it. There can be a million of them, and the
    /// names themselves take more memory than all the rest.
    pub id: u64,
    /// When its answer began to be written down.
    pub at: Option<u64>,
    /// Its place in [`Track::models`].
    pub model: usize,
    pub tokens: Tokens,
    /// After how many messages of the person it came. Only in the main file.
    pub round: usize,
    /// Whether it came before any message, so that nobody knows how long it took.
    pub adrift: bool,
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
    /// Whether the agent had to work behind whoever launched it, if that is said.
    pub behind: Option<bool>,
    /// Whether the answers of other tools came in the same line. Then it can have been answered before.
    pub along: bool,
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
    /// The first line that is of this file. Two that begin with the same one have a copy of something.
    pub first: Option<u64>,
    /// How often what was before was summed up, because it did not fit any more or somebody asked for it. No line of an answer
    /// is of the request for that.
    pub summaries: u64,
}

impl Track {
    /// Reads a file, and says which lines it has. `launchers` are the calls that are known to have launched an agent, and
    /// `copied` the lines of another agent: whoever begins with a copy of them has not done that.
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
    /// The place of each request, by the fingerprint of its name.
    requests: HashMap<u64, usize>,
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
        if let Some(name) = fingerprint(line) {
            if self.copied.contains(&name) || !self.lines.insert(name) {
                return;
            }
            self.track.first.get_or_insert(name);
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
            Some("user") if !line.message.0.content.results.is_empty() && !self.is_copy(line) => {
                self.results(&line.message.0, at);
            }
            Some("user") => self.message(line, at),
            Some("attachment") => self.queued(line, at),
            _ => {}
        }
    }

    /// Whether this is how a copy of whoever launched it is born: it begins with the answer that did it, and its task comes
    /// next to what the tool said there.
    fn is_copy(&self, line: &Line<'_>) -> bool {
        self.whose == Whose::Subagent && self.now == Now::Nothing && line.message.0.content.opening == Opening::Words
    }

    /// Something that comes in and is not the result of a tool. Most of it is for nobody.
    fn message(&mut self, line: &Line<'_>, at: Option<u64>) {
        let content = &line.message.0.content;
        let origin = &line.origin.0.kind;
        let peer = origin.is("peer");
        if line.turn_companion.yes() || line.source_tool_use_id.text().is_some() {
            return;
        }
        if line.is_compact_summary.yes() {
            self.track.summaries += 1;
            return;
        }
        if content.list && content.opening == Opening::Interrupted {
            return;
        }
        let source = line.prompt_source.text();
        if self.whose == Whose::Main && source.is_none() && content.opening == Opening::ByHand {
            self.by_hand = at;
            return;
        }
        // A command for Claude does not say where it comes from, or only that it is of a person.
        let words = matches!(content.opening, Opening::Words | Opening::Asked);
        let asked = source.is_none() && (content.opening == Opening::Asked || (words && origin.is("human")));
        let typed = asked || matches!(source, Some("typed" | "queued" | "sdk" | "suggestion_accepted"));
        let person = self.whose == Whose::Main && typed && !peer && !line.is_meta.yes();
        let for_it = match self.whose {
            // Any other place where a message can come from is not of the person, and yet it is for it.
            Whose::Main => person || peer || (source.is_some() && !line.is_meta.yes()),
            Whose::Subagent => {
                let words = content.opening != Opening::Nothing;
                let command = source.is_none() && content.opening == Opening::Command;
                let born = self.now == Now::Nothing;
                peer || source.is_some() || (words && (born || (line.is_meta.yes() && !command)))
            }
        };
        if let Some(at) = at.filter(|_| for_it) {
            if !content.results.is_empty() {
                self.forget();
            }
            self.begin(at, person.then_some(at));
        }
    }

    /// What was done before this was done by another one. A request that is in two files is known by its name, and a tool is not.
    fn forget(&mut self) {
        self.track.tools.clear();
        self.track.launches.clear();
        self.open.clear();
        self.launched = 0;
    }

    /// What somebody says while it works. It comes later in the file than when it was said, with the next result of a tool.
    fn queued(&mut self, line: &Line<'_>, at: Option<u64>) {
        let one = &line.attachment.0;
        let said = one.command_mode.is("prompt");
        if !one.kind.is("queued_command") || !(said || one.command_mode.is("task-notification")) {
            return;
        }
        let origin = one.origin.0.kind.text();
        let person =
            self.whose == Whose::Main && said && !one.is_meta.yes() && origin.is_none_or(|origin| origin == "human");
        if let Some(at) = at {
            // It was in the middle of something, so nothing is lost between that and this.
            let since = match self.now {
                Now::Nothing => at,
                Now::Asked(last) | Now::Working((_, last)) => at.min(last),
            };
            self.begin(since, person.then_some(at));
        }
    }

    /// A message for it, and when the person said it, if it is of the person.
    fn begin(&mut self, at: u64, said: Option<u64>) {
        self.by_hand = None;
        self.track.rounds.extend(said);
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
                self.begin(asked, Some(asked));
            }
            self.work(at);
        }
        if let Some(effort) = line.effort.text().map(proper)
            && self.track.effort.as_deref() != Some(effort)
        {
            self.track.effort = Some(effort.to_owned());
        }
        let message = &line.message.0;
        for one in &message.content.uses {
            self.call(one.id.text(), proper(one.name.text().unwrap_or_default()), one.behind, at);
        }
        let model = message.model.text();
        // Without a name for the answer nobody knows which lines are of the same one, so each one that says its tokens counts.
        let id = message.id.text().or_else(|| line.uuid.text().filter(|_| message.usage.is_some()));
        if let Some(id) = id.filter(|_| model != Some(NOBODY)) {
            let mut name = DefaultHasher::new();
            id.hash(&mut name);
            self.request(
                name.finish(),
                model.map_or(UNKNOWN, proper_model),
                message.usage.as_ref().map(|usage| &usage.0),
                at,
            );
        }
    }

    fn request(&mut self, id: u64, model: &str, usage: Option<&Usage<'_>>, at: Option<u64>) {
        let place = self.track.models.iter().position(|one| one == model).unwrap_or_else(|| {
            self.track.models.push(model.to_owned());
            self.track.models.len() - 1
        });
        let next = self.track.requests.len();
        let known = *self.requests.entry(id).or_insert(next);
        if known == next {
            let round = self.track.rounds.len();
            let adrift = self.now == Now::Nothing;
            self.track.requests.push(Request { id, at, model: place, tokens: Tokens::default(), round, adrift });
        }
        let request = &mut self.track.requests[known];
        request.model = place;
        if let Some(usage) = usage {
            request.tokens = Tokens::of(usage);
        }
    }

    /// The use of a tool begins.
    fn call(&mut self, id: Option<&str>, name: &str, behind: Option<bool>, at: Option<u64>) {
        if id.is_some_and(|id| self.open.contains_key(id)) {
            return;
        }
        let tool = self.track.tools.entry(name.to_owned()).or_default();
        tool.calls += 1;
        tool.unfinished += 1;
        let Some(id) = id else { return };
        let launches = LAUNCHERS.contains(&name) || self.launchers.contains(id);
        let launch = at.filter(|_| launches).map(|begin| {
            self.track.launches.push(Launch { call: id.to_owned(), begin, end: None, behind, along: false });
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
                let launch = &mut self.track.launches[launch];
                (launch.end, launch.along) = (at, message.content.results.len() > 1);
            }
        }
    }

    fn finish(mut self) -> (Track, Lines) {
        self.stop();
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
    let queued = line.attachment.0.kind.is("queued_command");
    let kind = line.kind.text().filter(|kind| queued || matches!(*kind, "assistant" | "user"))?;
    let message = &line.message.0;
    let mut name = DefaultHasher::new();
    (kind, line.uuid.text()?, line.timestamp.text(), line.prompt_source.text(), message.id.text()).hash(&mut name);
    message.content.uses.iter().for_each(|one| one.id.text().hash(&mut name));
    message.content.results.iter().for_each(|one| one.id.text().hash(&mut name));
    Some(name.finish())
}

/// What a tool is called, if that can be the name of one. When a model writes a call wrong, what it asked for can be
/// where the name should be, and that is something that was said.
pub(crate) fn proper(name: &str) -> &str {
    named(name, b"_-")
}

/// The same, for a model. Whoever gives them can have a longer way to say which one it is, such as
/// `us.anthropic.claude-opus-5-6-v1:0`, but it is no path.
fn proper_model(name: &str) -> &str {
    if name.starts_with(|one: char| one.is_ascii_alphanumeric()) { named(name, b"_-.:/@[]") } else { UNKNOWN }
}

/// This name, if it is not too long and has only letters, digits and these signs.
fn named<'a>(name: &'a str, signs: &[u8]) -> &'a str {
    let good = |one: u8| one.is_ascii_alphanumeric() || signs.contains(&one);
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
        assert_eq!((track.requests[0].adrift, track.stretches, track.spans.len()), (true, 0, 0));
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
    fn what_cannot_be_the_name_of_a_model_is_not_said() {
        for name in ["claude-opus-5-6", "us.anthropic.claude-opus-5-6-v1:0", "claude-opus-5-6@20261001", "acme/one[1m]"]
        {
            assert_eq!(proper_model(name), name);
        }
        for said in ["", "two words", "/home/ana", "~/shop", "C:\\shop", &"x".repeat(LONGEST_NAME + 1)] {
            assert_eq!(proper_model(said), UNKNOWN, "{said}");
        }
    }

    #[test]
    fn a_moment_is_read_as_it_is_written() {
        assert_eq!(moment("2026-12-01T10:00:00.123Z"), Some(1_796_119_200_123));
        assert_eq!(moment("1950-01-01T00:00:00Z"), Some(0));
        assert_eq!(moment("yesterday"), None);
    }
}
