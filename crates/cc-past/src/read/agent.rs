//! From the lines of one file to what its agent did.

use super::json;
use super::lines::{Line, Lines};
use super::names::{self, Shared};
use crate::facts::{Agent, Call, Mark, Moment, Request, STRANGE, Tokens, What};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::hash::{BuildHasher, RandomState};
use std::io::Read;

/// How long a line can be. The longest that anybody has seen has 5 MB.
const LONGEST: usize = 64 << 20;
/// More tokens than this in one request make no sense.
const MOST: i64 = 1_000_000_000;
/// How what Claude Code writes when somebody stops it begins, as it is in JSON.
const STOPPED: &str = "\"[Request interrupted";

/// What the file of an agent says.
#[derive(Debug, Default)]
pub struct Told {
    /// What it did. The file does not say its name.
    pub agent: Agent,
    /// Where it began to work. Nothing if no line says it.
    pub folder: Option<String>,
    /// How many of its lines are broken.
    pub broken: i64,
}

/// Whose file it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose<'a> {
    /// The one of the main agent.
    Main,
    /// The one of an agent that somebody launched.
    Other {
        /// The id of the call that did it, if anybody knows.
        launched_by: Option<&'a str>,
    },
}

/// Reads the file of an agent.
pub fn read(from: impl Read, whose: Whose<'_>, shared: &mut Shared) -> std::io::Result<Told> {
    let mut lines = Lines::of(from, LONGEST);
    let mut reader = Reader {
        whose,
        shared,
        told: Told::default(),
        last: None,
        launched: false,
        prints: RandomState::new(),
        requests: HashMap::new(),
        calls: HashMap::new(),
    };
    while let Some(line) = lines.next_line()? {
        let fine = match line {
            Line::Whole(line) => line.trim_ascii().is_empty() || reader.take(line),
            // If it is not whole, somebody is writing it.
            Line::Last(line) => {
                reader.take(line);
                true
            }
            Line::TooLong => false,
        };
        reader.told.broken += i64::from(!fine);
    }
    Ok(reader.told)
}

struct Reader<'a> {
    whose: Whose<'a>,
    shared: &'a mut Shared,
    told: Told,
    /// When the last line was that says when it was.
    last: Option<Moment>,
    /// Whether this agent has already got what it was launched with.
    launched: bool,
    /// Where each id is. A print of it is enough to know it again, and takes less than another copy.
    prints: RandomState,
    requests: HashMap<u64, usize>,
    calls: HashMap<u64, usize>,
}

/// What a line `user` says, as it is written.
struct Entered<'a> {
    content: &'a str,
    meta: &'a str,
    summary: &'a str,
    source: &'a str,
    origin: &'a str,
}

impl Reader<'_> {
    /// Takes what a line says, and answers whether it is JSON.
    fn take(&mut self, line: &[u8]) -> bool {
        let names =
            ["type", "timestamp", "cwd", "effort", "message", "isMeta", "isCompactSummary", "promptSource", "origin"];
        let found = std::str::from_utf8(line).ok().and_then(|line| json::fields(line, names));
        let Some([kind, when, cwd, effort, message, meta, summary, source, origin]) = found else { return false };
        if self.whose == Whose::Main && self.told.folder.is_none() {
            self.told.folder = json::text(cwd).filter(|folder| !folder.is_empty()).map(String::from);
        }
        if kind != "\"assistant\"" && kind != "\"user\"" {
            return true;
        }
        // One that does not say when it was is of the time of the one before.
        let Some(at) = json::text(when).and_then(|when| Moment::parse(&when)).or(self.last) else { return true };
        self.last = Some(at);
        if kind == "\"assistant\"" {
            self.told.agent.effort = names::name(effort).or(self.told.agent.effort.take());
            self.wrote(at, message);
        } else {
            let [content] = json::within(message, ["content"]);
            self.entered(at, &Entered { content, meta, summary, source, origin });
        }
        true
    }

    fn mark(&mut self, at: Moment, what: What) {
        self.told.agent.marks.push(Mark { at, what });
    }

    /// The agent wrote something.
    fn wrote(&mut self, at: Moment, message: &str) {
        self.mark(at, What::Wrote);
        let [id, model, content, usage] = json::within(message, ["id", "model", "content", "usage"]);
        if let Some(id) = names::id(id).filter(|_| model != "\"<synthetic>\"") {
            self.asked(at, id, names::name(model), tokens(usage));
        }
        json::each(content, |block| {
            let [kind, id, name] = json::within(block, ["type", "id", "name"]);
            if let Some(id) = names::id(id).filter(|_| kind == "\"tool_use\"") {
                self.used(at, id, names::name(name));
            }
        });
    }

    /// An answer has several lines, and the last one that says something is right.
    fn asked(&mut self, at: Moment, id: String, model: Option<String>, tokens: Option<Tokens>) {
        let all = &mut self.told.agent.requests;
        match self.requests.entry(self.prints.hash_one(&id)) {
            Entry::Occupied(place) => {
                let request = &mut all[*place.get()];
                request.tokens = tokens.unwrap_or(request.tokens);
                if let Some(model) = model.filter(|model| **model != *request.model) {
                    request.model = self.shared.one(&model);
                }
            }
            Entry::Vacant(place) => {
                place.insert(all.len());
                let model = self.shared.one(model.as_deref().unwrap_or(STRANGE));
                all.push(Request { id, at, model, tokens: tokens.unwrap_or_default() });
            }
        }
    }

    fn used(&mut self, at: Moment, id: String, tool: Option<String>) {
        let all = &mut self.told.agent.calls;
        if let Entry::Vacant(place) = self.calls.entry(self.prints.hash_one(&id)) {
            place.insert(all.len());
            let tool = self.shared.one(tool.as_deref().unwrap_or(STRANGE));
            all.push(Call { id, tool, at, ended: None, failed: false });
        }
    }

    /// Something got into the conversation, and it is not always a message.
    fn entered(&mut self, at: Moment, line: &Entered<'_>) {
        let (mut answered, mut forked, mut stopped) = (false, false, None);
        json::each(line.content, |block| {
            let [kind, id, failed, text] = json::within(block, ["type", "tool_use_id", "is_error", "text"]);
            match kind {
                "\"tool_result\"" => {
                    answered = true;
                    if let Some(id) = names::id(id) {
                        forked |= self.whose == Whose::Other { launched_by: Some(&id) };
                        self.answered(at, &id, failed == "true");
                    }
                }
                // Only how the first text begins.
                "\"text\"" => stopped = stopped.or(Some(text.starts_with(STOPPED))),
                _ => {}
            }
        });
        if forked {
            self.begin();
        }
        // What a fork has to do comes next to the result of the call that launched it. Without a file that says which
        // call it was, it is the first text.
        let first = self.whose != Whose::Main && !self.launched && stopped == Some(false);
        let what = if answered && !forked && !first {
            Some(What::Answered)
        } else {
            self.message(line, stopped == Some(true))
        };
        if let Some(what) = what {
            self.mark(at, what);
        }
    }

    /// The first result of a call is the one that counts.
    fn answered(&mut self, at: Moment, id: &str, failed: bool) {
        let place = self.calls.get(&self.prints.hash_one(id));
        if let Some(call) = place.map(|&place| &mut self.told.agent.calls[place])
            && call.ended.is_none()
        {
            (call.ended, call.failed) = (Some(at), failed);
        }
    }

    /// Forgets all that is before. A fork is an agent that goes on from what another one knows, so its file begins with
    /// a copy of lines that are not its own work.
    fn begin(&mut self) {
        self.told.agent = Agent::default();
        self.requests.clear();
        self.calls.clear();
        self.launched = false;
        self.whose = Whose::Other { launched_by: None };
    }

    /// Whether a line without results is a message for this agent. The first question that fits decides.
    fn message(&mut self, line: &Entered<'_>, stopped: bool) -> Option<What> {
        let [origin] = json::within(line.origin, ["kind"]);
        let (peer, ended) = (origin == "\"peer\"", origin == "\"task-notification\"");
        let typed = matches!(line.source, "\"typed\"" | "\"queued\"" | "\"sdk\"");
        let meta = line.meta == "true";
        if line.summary == "true" {
            return None;
        }
        if self.whose != Whose::Main {
            // The first one is what it was launched with, whatever it says of itself.
            let first = !stopped && !std::mem::replace(&mut self.launched, true);
            // A list comes with a picture that it has read, or with a skill, and is a message for nobody.
            let later = meta && line.content.starts_with('"');
            let message = first || (!stopped && (later || peer || ended || typed));
            return message.then_some(What::Message { person: false });
        }
        if peer {
            return Some(What::Message { person: false });
        }
        if meta || stopped {
            return None;
        }
        let notice = ended && line.source == "\"system\"";
        (typed || notice).then_some(What::Message { person: typed })
    }
}

/// What was used, if it says anything of it.
fn tokens(usage: &str) -> Option<Tokens> {
    let names =
        ["input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens", "cache_creation"];
    let [input, output, read, written, apart] = json::within(usage, names);
    let [short, long] = json::within(apart, ["ephemeral_5m_input_tokens", "ephemeral_1h_input_tokens"]);
    let all = [input, output, read, written, short, long].map(|number| json::number(number, MOST));
    if all.iter().all(Option::is_none) {
        return None;
    }
    let [input, output, cache_read, written, short, long] = all;
    let long = long.unwrap_or(0);
    // What was written is both together. If nobody says for how long, it is for 5 minutes.
    let short = short.unwrap_or_else(|| (written.unwrap_or(0) - long).max(0));
    Some(Tokens {
        input: input.unwrap_or(0),
        output: output.unwrap_or(0),
        cache_read: cache_read.unwrap_or(0),
        cache_write_5m: short,
        cache_write_1h: long,
    })
}
