//! What one file says of its agent: when it worked, for whom, what it asked the model and which tools it used.
//!
//! Lines come one after another and none of them stays. Ids are only for knowing whether two things are the same, so a
//! fingerprint is enough.

use super::clean::clean;
use super::line::{Begins, Line, Outcome, Text, Use};
use super::lines::{Lines, Next};
use crate::answer::Tokens;
use lab_core::say::UNKNOWN;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead};
use std::sync::Arc;

/// The model of what the program itself writes when something goes wrong.
const NO_MODEL: &str = "<synthetic>";

/// From a moment to another one, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub from: i64,
    pub to: i64,
}

/// What stands for an id.
pub type Key = u64;

/// The key of an id.
pub fn key(id: impl Hash) -> Key {
    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    hasher.finish()
}

/// Something that was asked to a model.
#[derive(Debug, Clone)]
pub struct Request {
    pub key: Key,
    /// When its first line was written.
    pub at: i64,
    /// Nothing if no line says it.
    pub model: Option<Arc<str>>,
    /// What its last line says.
    pub tokens: Tokens,
}

/// The use of a tool.
#[derive(Debug, Clone)]
pub struct Call {
    pub key: Key,
    pub tool: Arc<str>,
    pub from: i64,
    /// When its result came, if it did.
    pub to: Option<i64>,
    pub failed: bool,
    /// In which stretch it was made.
    pub stretch: usize,
}

/// What a file says. Everything is in the order of the file.
#[derive(Debug, Default)]
pub struct Transcript {
    /// From each message for the agent to the last thing that it did for it.
    pub stretches: Vec<Span>,
    /// From each message of another agent to the end of the last stretch before the next one.
    pub errands: Vec<Span>,
    /// When a person wrote.
    pub people: Vec<i64>,
    pub requests: Vec<Request>,
    pub calls: Vec<Call>,
    pub effort: Option<Arc<str>>,
    pub place: Place,
    pub broken: u64,
}

/// Where the agent worked: only the names of the last folders.
#[derive(Debug, Default)]
pub struct Place {
    /// That of the first one.
    pub first: Option<String>,
    /// That of the one from which the folder of the project has its name.
    pub fitting: Option<String>,
}

/// Who sends a message to an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sender {
    /// Whoever sits in front of it.
    Person,
    /// Another agent, with something to do.
    Agent,
    /// The program, because something has ended, or another session.
    Program,
}

/// Whose file it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    /// That of the session: the agent to which a person writes.
    Main,
    /// That of an agent that another one launched.
    Subagent,
}

/// Reads a whole file.
pub fn read(from: impl BufRead, whose: Whose, folder: &str) -> io::Result<Transcript> {
    let mut lines = Lines::of(from);
    let mut writer = Writer::new(whose, folder);
    while let Some(next) = lines.read_next()? {
        match next {
            Next::TooLong => writer.done.broken += 1,
            Next::Line { bytes, .. } if bytes.iter().all(u8::is_ascii_whitespace) => {}
            Next::Line { bytes, ended } => match Line::read(bytes) {
                Some(line) => writer.line(&line),
                // Somebody is still writing the last one.
                None if !ended => {}
                None => writer.done.broken += 1,
            },
        }
    }
    Ok(writer.done)
}

/// Puts together what the lines say.
struct Writer<'a> {
    whose: Whose,
    folder: &'a str,
    done: Transcript,
    /// A message for the agent that nobody has answered yet.
    asked: Option<i64>,
    /// The same, of another agent.
    errand: Option<i64>,
    /// Whether a line has said who wrote it. Before that, the file is of an older version.
    sources: bool,
    requests: HashMap<Key, usize>,
    calls: HashMap<Key, usize>,
    /// Each name once, however many lines say it.
    words: HashSet<Arc<str>>,
}

impl<'a> Writer<'a> {
    fn new(whose: Whose, folder: &'a str) -> Self {
        Self {
            whose,
            folder,
            done: Transcript::default(),
            asked: None,
            errand: None,
            sources: false,
            requests: HashMap::new(),
            calls: HashMap::new(),
            words: HashSet::new(),
        }
    }

    fn line(&mut self, line: &Line<'_>) {
        if let Some(cwd) = &line.cwd {
            self.done.place.worked_in(cwd, self.folder);
        }
        match (line.kind.as_deref(), line.at) {
            (Some("assistant"), Some(at)) => self.answer(line, at),
            (Some("user"), Some(at)) => self.comes_in(line, at),
            // Without its time nobody knows where it goes.
            (Some("assistant" | "user"), None) => self.done.broken += 1,
            _ => {}
        }
    }

    /// A piece of an answer.
    fn answer(&mut self, line: &Line<'_>, at: i64) {
        self.works(at);
        if let Some(effort) = line.effort.as_deref().and_then(|effort| self.word(effort)) {
            self.done.effort = Some(effort);
        }
        for one in &line.message.uses {
            self.uses(one, at);
        }
        if line.message.model.as_deref() != Some(NO_MODEL) {
            self.request(line, at);
        }
    }

    fn request(&mut self, line: &Line<'_>, at: i64) {
        let message = &line.message;
        let key = match message.id.as_deref().or(line.uuid.as_deref()) {
            Some(id) => key(id),
            // A copy of it says the same at the same time.
            None => key((at, message.written)),
        };
        let model = message.model.as_deref().and_then(|model| self.word(model));
        let place = *self.requests.entry(key).or_insert(self.done.requests.len());
        if place == self.done.requests.len() {
            self.done.requests.push(Request { key, at, model: None, tokens: Tokens::default() });
        }
        let request = &mut self.done.requests[place];
        request.model = model.or(request.model.take());
        request.tokens = message.usage.unwrap_or(request.tokens);
    }

    fn uses(&mut self, one: &Use<'_>, at: i64) {
        let key = key(&*one.id);
        if self.calls.contains_key(&key) {
            return;
        }
        let tool = one.name.as_deref().and_then(|name| self.word(name)).unwrap_or_else(|| UNKNOWN.into());
        self.calls.insert(key, self.done.calls.len());
        let stretch = self.done.stretches.len() - 1;
        self.done.calls.push(Call { key, tool, from: at, to: None, failed: false, stretch });
    }

    /// The results of tools, or a message for somebody, or for nobody.
    fn comes_in(&mut self, line: &Line<'_>, at: i64) {
        self.sources |= line.source.is_some();
        if !line.message.results.is_empty() {
            self.works(at);
            for one in &line.message.results {
                self.result(one, at);
            }
            return;
        }
        let from = match self.whose {
            Whose::Main => for_main(line, !self.sources),
            Whose::Subagent => for_subagent(line),
        };
        match from {
            Some(Sender::Person) => self.done.people.push(at),
            Some(Sender::Agent) => self.errand = Some(at),
            Some(Sender::Program) => {}
            None => return,
        }
        self.asked = Some(at);
    }

    fn result(&mut self, one: &Outcome<'_>, at: i64) {
        let Some(place) = one.of.as_deref().and_then(|id| self.calls.get(&key(id))) else { return };
        let call = &mut self.done.calls[*place];
        if call.to.is_none() {
            (call.to, call.failed) = (Some(at), one.failed);
        }
    }

    /// The agent did something at this moment: its stretch goes on until then, or begins.
    fn works(&mut self, at: i64) {
        let done = &mut self.done;
        match (self.asked.take(), done.stretches.last_mut()) {
            (Some(from), _) => done.stretches.push(Span { from, to: at.max(from) }),
            (None, Some(stretch)) => stretch.to = stretch.to.max(at),
            // The message was in a line that is broken. What came after it was work all the same.
            (None, None) => done.stretches.push(Span { from: at, to: at }),
        }
        let stretch = done.stretches[done.stretches.len() - 1];
        match (self.errand.take(), done.errands.last_mut()) {
            (Some(from), _) => done.errands.push(Span { from, to: stretch.to }),
            (None, Some(errand)) => errand.to = errand.to.max(stretch.to),
            (None, None) => done.errands.push(stretch),
        }
    }

    fn word(&mut self, text: &str) -> Option<Arc<str>> {
        if let Some(word) = self.words.get(text) {
            return Some(word.clone());
        }
        let text = clean(text)?;
        if let Some(word) = self.words.get(text.as_str()) {
            return Some(word.clone());
        }
        let word: Arc<str> = text.into();
        self.words.insert(word.clone());
        Some(word)
    }
}

/// Whether a line is a message for the main agent, and whose.
fn for_main(line: &Line<'_>, old: bool) -> Option<Sender> {
    if line.origin.as_deref() == Some("peer") {
        return Some(Sender::Program);
    }
    let text = line.message.text;
    if line.meta || line.summary || text.is_some_and(|text| text.in_a_list && text.begins == Begins::Interruption) {
        return None;
    }
    let notice = line.origin.as_deref() == Some("task-notification");
    match line.source.as_deref() {
        Some("typed" | "queued" | "sdk") => Some(Sender::Person),
        Some("system") if notice => Some(Sender::Program),
        // Nothing says who wrote it. In a file of an older version, only the text can tell.
        None if old => match text?.begins {
            Begins::Notice => Some(Sender::Program),
            Begins::Other if notice => Some(Sender::Program),
            Begins::Other => Some(Sender::Person),
            Begins::Command | Begins::Interruption => None,
        },
        _ => None,
    }
}

/// Whether a line is a message for a subagent, and whose.
fn for_subagent(line: &Line<'_>) -> Option<Sender> {
    let Text { begins, .. } = line.message.text.filter(|_| !line.summary)?;
    match begins {
        Begins::Command | Begins::Interruption => None,
        Begins::Notice => Some(Sender::Program),
        Begins::Other if line.origin.as_deref() == Some("task-notification") => Some(Sender::Program),
        Begins::Other => Some(Sender::Agent),
    }
}

impl Place {
    fn worked_in(&mut self, cwd: &str, folder: &str) {
        if self.fitting.is_some() {
            return;
        }
        let fits = names(folder, cwd);
        if !fits && self.first.is_some() {
            return;
        }
        let last = cwd.rsplit(['/', '\\']).find(|name| !name.is_empty()).and_then(clean);
        if fits {
            self.fitting.clone_from(&last);
        }
        self.first = self.first.take().or(last);
    }
}

/// Whether the folder of a project has its name from this place: everything that is not a letter or a digit is a `-`.
fn names(folder: &str, cwd: &str) -> bool {
    let plain = |all: fn(char) -> bool| {
        // A letter that takes two places in UTF-16 becomes two.
        let one = |letter: char| if all(letter) { (letter, 1) } else { ('-', letter.len_utf16()) };
        folder.chars().eq(cwd.chars().map(one).flat_map(|(letter, times)| std::iter::repeat_n(letter, times)))
    };
    plain(|letter| letter.is_ascii_alphanumeric()) || plain(char::is_alphanumeric)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_has_the_name_of_a_place_without_its_marks() {
        assert!(names("-home-ana-shop", "/home/ana/shop") && names("-home-ana-shop", "/home/ana-shop"));
        assert!(names("-home-ana-a-o-2", "/home/ana/año_2") && names("-home-ana-año", "/home/ana/año"));
        assert!(names("---", "/\u{1f600}"));
        assert!(!names("-home-ana-shop", "/home/ana/shop/web") && !names("-home-ana-shop", "/home/ana"));
    }

    #[test]
    fn a_place_is_only_the_name_of_its_last_folder() {
        let name = |places: &[&str]| {
            let mut place = Place::default();
            places.iter().for_each(|cwd| place.worked_in(cwd, "-home-ana-shop"));
            (place.fitting, place.first)
        };
        let some = |name: &str| Some(name.to_owned());
        assert_eq!(name(&["/tmp/other/", "/home/ana/shop", "/home/ana-shop"]), (some("shop"), some("other")));
        assert_eq!(name(&["/", "/tmp/a", "/tmp/b"]), (None, some("a")));
        assert_eq!(name(&["C:\\Users\\ana\\web"]), (None, some("web")));
        assert_eq!(name(&[]), (None, None));
    }
}
