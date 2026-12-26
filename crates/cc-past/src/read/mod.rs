//! From the files of Claude Code to what happened. What was said is in those files too, and it stays here: nothing that
//! comes out has a place for it.
//!
//! Files are only read. A link among them is not followed, and a file that cannot be read is said and does not stop the
//! rest.

use crate::json::Utc;
use crate::model::{Agent, Call, Event, Launch, MAIN, Ms, Request, Sender, Session, Tokens, Unread, What, Which};
use crate::problem::{Problem, reason};
use crate::say::{cut, minute};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use lab_core::folder::{Folder, Kind};
use lab_core::say::UNKNOWN;
use serde_json::Value;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, BufRead, BufReader, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How many letters a name has at most.
const LONGEST_NAME: usize = 200;
/// What says how an agent is called is never larger than this.
const LARGEST_META: u64 = 64 << 10;
/// What Claude Code writes in the place of the model when it was itself who wrote.
const NO_MODEL: &str = "<synthetic>";

/// A name as it may get out. Every text that goes from a file to an answer comes through here, whatever it names: it loses
/// what a terminal obeys, what looks like a secret, an address or somebody's folder, and what is too much of it.
pub fn clean(text: &str) -> String {
    // Nobody looks for secrets in megabytes. And the last cut comes after looking, for half a secret is not recognised.
    let some: String = text.chars().take(20 * LONGEST_NAME).collect();
    cut(lab_core::private::scrub(&cc_report::doc::plain(&some)).trim(), LONGEST_NAME)
}

/// Where Claude Code keeps its sessions: the `projects` of `CLAUDE_CONFIG_DIR`, or of `.claude` in `HOME`. Nothing, if
/// nobody says either.
pub fn usual(config: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let said = |value: Option<OsString>| value.filter(|value| !value.is_empty()).map(PathBuf::from);
    said(config).or_else(|| said(home).map(|home| home.join(".claude"))).map(|folder| folder.join("projects"))
}

/// The sessions of a folder. Opening it reads names, and nothing of what is inside of a file.
#[derive(Debug, Default)]
pub struct Past {
    folder: Option<Folder>,
    found: Vec<Found>,
    notes: Vec<String>,
}

/// A session that is there, and that nobody has read yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its id.
    pub id: String,
    /// In how many folders there is one with this id. Nearly always in one.
    pub folders: usize,
    /// The folder of its project. Nothing: it is in the one that somebody said.
    place: Option<OsString>,
    /// The name of its file, without `.jsonl`.
    name: String,
}

impl Past {
    /// Looks at what there is. It takes the folder `projects`, the one that has it inside, or that of a single project.
    pub fn open(folder: &Path) -> io::Result<Self> {
        let mut folder = Folder::open(folder)?;
        if folder.kind("projects")? == Some(Kind::Folder) {
            folder = folder.enter("projects")?;
        }
        let here = folder.entries()?;
        let (mut found, mut notes) = (sessions(&here, None), Vec::new());
        if found.is_empty() {
            for (name, _) in here.iter().filter(|(_, kind)| *kind == Kind::Folder) {
                match folder.enter(name).and_then(|inside| inside.entries()) {
                    Ok(inside) => found.extend(sessions(&inside, Some(name))),
                    Err(problem) => notes.push(format!("a folder cannot be read: {}", reason(problem.kind()))),
                }
            }
        }
        let mut folders: HashMap<String, usize> = HashMap::new();
        for one in &found {
            *folders.entry(one.id.clone()).or_default() += 1;
        }
        for one in &mut found {
            one.folders = folders[&one.id];
        }
        found.sort_by(|a, b| (&a.id, &a.place).cmp(&(&b.id, &b.place)));
        Ok(Self { folder: Some(folder), found, notes })
    }

    /// Without any session: for a computer that has none yet.
    pub fn none() -> Self {
        Self::default()
    }

    /// Where the sessions are, so that nobody writes there.
    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_ref().map(Folder::path)
    }

    /// All of them, by id.
    pub fn sessions(&self) -> &[Found] {
        &self.found
    }

    /// The one that somebody means with an id, or with the beginning of one. If several begin like that, the clock of
    /// `zone` says when each one did.
    pub fn find(&self, typed: &str, zone: &TimeZone) -> Result<&Found, Problem> {
        if typed.is_empty() || !typed.chars().all(|one| one.is_ascii_alphanumeric() || matches!(one, '-' | '_')) {
            return Err(Problem::NotAnId);
        }
        if let Some(whole) = self.found.iter().find(|one| one.id == typed) {
            return Ok(whole);
        }
        let mut some: Vec<&Found> = self.found.iter().filter(|one| one.id.starts_with(typed)).collect();
        some.dedup_by(|a, b| a.id == b.id);
        match some[..] {
            [] => Err(Problem::Nobody(typed.to_owned())),
            [one] => Ok(one),
            _ => {
                let say = |one: &&Found| {
                    let id = one.id.get(..self.letters()).unwrap_or(&one.id);
                    self.start(one).0.map_or(id.to_owned(), |at| format!("{id} ({})", minute(Utc(at), zone)))
                };
                let said: Vec<String> = some.iter().take(5).map(say).collect();
                Err(Problem::Several { typed: typed.to_owned(), more: some.len() - said.len(), some: said })
            }
        }
    }

    /// How many letters of an id are enough here to tell it from the others: 8, or more.
    pub fn letters(&self) -> usize {
        let same = |a: &str, b: &str| a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count();
        let pairs = self.found.windows(2).filter(|pair| pair[0].id != pair[1].id);
        pairs.map(|pair| same(&pair[0].id, &pair[1].id) + 1).max().unwrap_or(0).max(8)
    }

    /// What could not be looked at, without saying what it is called.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// The project of a session: the same one that [`Session::project`] has. It reads only the beginning of its file, or all
    /// of it if the main agent does not say it.
    pub fn project(&self, one: &Found) -> Option<String> {
        self.start(one).1
    }

    /// All the projects, by when the first session of each one began. It reads as much as [`Past::project`] does.
    pub fn projects(&self) -> Vec<String> {
        let mut first: HashMap<String, Ms> = HashMap::new();
        for (at, project) in self.found.iter().map(|one| self.start(one)) {
            if let Some(project) = project {
                let first = first.entry(project).or_insert(Ms::MAX);
                *first = at.unwrap_or(Ms::MAX).min(*first);
            }
        }
        let mut all: Vec<(Ms, String)> = first.into_iter().map(|(project, at)| (at, project)).collect();
        all.sort();
        all.into_iter().map(|(_, project)| project).collect()
    }

    /// Reads a session with all of its agents.
    pub fn read(&self, one: &Found) -> Session {
        let mut session = Session { id: one.id.clone(), ..Session::default() };
        let mut files = vec![Reader::main()];
        let place = match self.place(one) {
            Ok(place) => place,
            Err(problem) => {
                session.unread.push(Unread { session: one.id.clone(), what: Which::Main, why: problem.kind() });
                session.agents.push(Agent { unread: true, ..files.remove(0).agent });
                return session;
            }
        };
        let mut unread = |what, problem: io::Error| {
            session.unread.push(Unread { session: one.id.clone(), what, why: problem.kind() });
        };
        if let Err(problem) = place.read(format!("{}.jsonl", one.name)).and_then(|file| files[0].read(file)) {
            files[0].agent.unread = true;
            unread(Which::Main, problem);
        }
        match place.enter(&one.name).and_then(|own| own.enter("subagents")) {
            Err(problem) if problem.kind() == ErrorKind::NotFound => {}
            Err(problem) => unread(Which::Agents, problem),
            Ok(inside) => {
                for (id, name) in inside.entries().into_iter().flatten().filter_map(|(name, _)| subagent(&name)) {
                    let mut file = Reader::of(&id);
                    match about(&inside, &name) {
                        Ok(about) => file.call_it(&about),
                        Err(problem) if problem.kind() == ErrorKind::NotFound => {}
                        Err(problem) => unread(Which::NameOf(id.clone()), problem),
                    }
                    if let Err(problem) = inside.read(format!("{name}.jsonl")).and_then(|lines| file.read(lines)) {
                        file.agent.unread = true;
                        unread(Which::Agent(id), problem);
                    }
                    files.push(file);
                }
            }
        }
        files[1..]
            .sort_by_key(|one| (one.agent.events.first().map_or(Ms::MAX, |event| event.at), one.agent.id.clone()));
        for at in 1..files.len() {
            let Some(by) = files[at].launched_by.take() else { continue };
            let call =
                files.iter().enumerate().find_map(|(agent, one)| Some(Launch { agent, call: *one.calls.get(&by)? }));
            files[at].agent.launch = call.filter(|call| call.agent != at);
        }
        session.broken = files.iter().map(|one| one.broken).sum();
        session.project = files.iter_mut().find_map(|one| one.project.take());
        session.agents = files.into_iter().map(|one| one.agent).collect();
        session
    }

    /// Reads them, and gives what `then` makes of each one, in this order. What was read goes when `then` ends.
    pub fn each<T: Send>(&self, some: &[&Found], then: impl Fn(Session) -> T + Sync) -> Vec<T> {
        some.iter().map(|one| then(self.read(one))).collect()
    }

    /// The folder where the file of a session is.
    fn place(&self, one: &Found) -> io::Result<Folder> {
        let all = self.folder.as_ref().ok_or(ErrorKind::NotFound)?;
        match &one.place {
            Some(name) => all.enter(name),
            None => Folder::open(all.path()),
        }
    }

    /// When a session began and in which project, by the first lines that say it. If the main agent does not, only reading
    /// all of it says who does.
    fn start(&self, one: &Found) -> (Option<Ms>, Option<String>) {
        let mut file = Reader::main();
        let lines = self.place(one).and_then(|place| place.read(format!("{}.jsonl", one.name)));
        for line in lines.into_iter().flat_map(|file| BufReader::new(file).split(b'\n')) {
            let Some(value) = line.ok().and_then(|line| serde_json::from_slice::<Value>(&line).ok()) else { continue };
            file.understand(&value);
            if let (Some(event), Some(_)) = (file.agent.events.first(), &file.project) {
                return (Some(event.at), file.project);
            }
        }
        let all = self.read(one);
        let first = all.agents.iter().filter_map(|agent| agent.events.first()).map(|event| event.at).min();
        (first, all.project)
    }
}

/// The sessions among the names of a folder.
fn sessions(names: &[(OsString, Kind)], place: Option<&OsString>) -> Vec<Found> {
    let session = |(name, kind): &(OsString, Kind)| {
        let name = name.to_str()?.strip_suffix(".jsonl").filter(|_| *kind == Kind::File)?;
        Some(Found { id: clean(name), folders: 1, place: place.cloned(), name: name.to_owned() })
    };
    names.iter().filter_map(session).collect()
}

/// The id of a subagent, and the name of its files, by that of the one with its lines.
fn subagent(name: &OsStr) -> Option<(String, String)> {
    let name = name.to_str()?.strip_suffix(".jsonl")?;
    Some((clean(name.strip_prefix("agent-")?), name.to_owned()))
}

/// What is written beside the lines of an agent: how it is called, and who launched it.
fn about(folder: &Folder, name: &str) -> io::Result<Value> {
    let mut text = Vec::new();
    folder.read(format!("{name}.meta.json"))?.take(LARGEST_META).read_to_end(&mut text)?;
    Ok(serde_json::from_slice(&text).unwrap_or_default())
}

/// What the file of an agent has said so far.
#[derive(Debug, Default)]
struct Reader {
    /// It is the file of the session itself.
    main: bool,
    agent: Agent,
    /// It has had the order that it was born with.
    born: bool,
    project: Option<String>,
    broken: u64,
    /// The name that the call that launched it has.
    launched_by: Option<String>,
    /// Where each call and each request is, by its name.
    calls: HashMap<String, usize>,
    requests: HashMap<Arc<str>, usize>,
}

impl Reader {
    fn main() -> Self {
        let agent = Agent { id: MAIN.to_owned(), kind: Some(MAIN.to_owned()), ..Agent::default() };
        Self { main: true, agent, ..Self::default() }
    }

    fn of(id: &str) -> Self {
        Self { agent: Agent { id: id.to_owned(), ..Agent::default() }, ..Self::default() }
    }

    fn call_it(&mut self, about: &Value) {
        if about.is_object() {
            self.agent.parent = Some(name(&about["parentAgentId"]).unwrap_or_else(|| MAIN.to_owned()));
        }
        self.agent.name = name(&about["description"]);
        self.agent.kind = name(&about["agentType"]);
        self.agent.effort = name(&about["effort"]);
        self.launched_by = about["toolUseId"].as_str().map(str::to_owned);
    }

    fn read(&mut self, file: File) -> io::Result<()> {
        let (mut file, mut line) = (BufReader::new(file), Vec::new());
        while file.read_until(b'\n', &mut line)? > 0 {
            match serde_json::from_slice(&line) {
                Ok(value @ Value::Object(_)) => self.understand(&value),
                // The last one, without its end, is still being written.
                _ => self.broken += u64::from(line.ends_with(b"\n") && !line.trim_ascii().is_empty()),
            }
            line.clear();
        }
        Ok(())
    }

    fn understand(&mut self, line: &Value) {
        let Some(at) = line["timestamp"].as_str().and_then(moment) else { return };
        if self.project.is_none() {
            self.project = line["cwd"].as_str().and_then(last_folder);
        }
        let what = match line["type"].as_str() {
            Some("assistant") => Some(self.wrote(at, line)),
            Some("user") => self.got(at, line),
            _ => None,
        };
        self.agent.events.extend(what.map(|what| Event { at, what }));
    }

    /// A piece of an answer.
    fn wrote(&mut self, at: Ms, line: &Value) -> What {
        let message = &line["message"];
        let mut more = false;
        for block in blocks(message).iter().filter(|block| block["type"] == "tool_use") {
            more = true;
            let id = block["id"].as_str().unwrap_or_default();
            if self.calls.contains_key(id) {
                continue;
            }
            self.calls.insert(id.to_owned(), self.agent.calls.len());
            let tool = name(&block["name"]).unwrap_or_else(|| UNKNOWN.to_owned()).into();
            self.agent.calls.push(Call { tool, at, done: None, failed: false });
        }
        if let Some(effort) = name(&line["effort"]) {
            self.agent.effort = Some(effort);
        }
        if let Some(id) = message["id"].as_str().filter(|_| message["model"] != NO_MODEL) {
            let tokens = tokens(&message["usage"]);
            if let Some(old) = self.requests.get(id) {
                // It comes with every piece, and the last one is right.
                self.agent.requests[*old].tokens = tokens;
            } else {
                let id: Arc<str> = id.into();
                self.requests.insert(id.clone(), self.agent.requests.len());
                let model = name(&message["model"]).unwrap_or_else(|| UNKNOWN.to_owned()).into();
                self.agent.requests.push(Request { id, at, model, tokens });
            }
        }
        What::Work { more }
    }

    /// Something that came in, and it is not always from a person.
    fn got(&mut self, at: Ms, line: &Value) -> Option<What> {
        let message = &line["message"];
        let results = blocks(message).iter().filter(|block| block["type"] == "tool_result");
        let mut more = false;
        for result in results {
            more = true;
            let Some(place) = result["tool_use_id"].as_str().and_then(|id| self.calls.get(id)) else { continue };
            let call = &mut self.agent.calls[*place];
            if call.done.is_none() {
                (call.done, call.failed) = (Some(at), result["is_error"] == true);
            }
        }
        if more {
            return Some(What::Work { more });
        }
        let stopped =
            |block: &Value| block["text"].as_str().is_some_and(|text| text.starts_with("[Request interrupted"));
        if blocks(message).iter().any(stopped) {
            return Some(What::Stopped);
        }
        let (meta, origin) = (line["isMeta"] == true, line["origin"]["kind"].as_str());
        if line["isCompactSummary"] == true {
            return None;
        }
        if origin == Some("peer") {
            return Some(What::Message(Sender::Peer));
        }
        let notice = origin == Some("task-notification");
        if self.main {
            let sender = match line["promptSource"].as_str() {
                _ if meta => None,
                Some("system") if notice => Some(Sender::Notice),
                Some("typed" | "queued" | "sdk") => Some(Sender::Person),
                _ => None,
            };
            return sender.map(What::Message);
        }
        if !std::mem::replace(&mut self.born, true) || meta {
            return Some(What::Message(Sender::Agent));
        }
        notice.then_some(What::Message(Sender::Notice))
    }
}

/// A text of a file, clean. Nothing, if there is none or nothing is left of it.
fn name(value: &Value) -> Option<String> {
    value.as_str().map(clean).filter(|name| !name.is_empty())
}

fn blocks(message: &Value) -> &[Value] {
    message["content"].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn moment(text: &str) -> Option<Ms> {
    u64::try_from(text.parse::<Timestamp>().ok()?.as_millisecond()).ok()
}

/// How the folder is called, and nothing of where it is. A path of Windows has other bars.
fn last_folder(path: &str) -> Option<String> {
    path.rsplit(['/', '\\']).map(clean).find(|name| !name.is_empty())
}

/// The usage of an answer. What went into the cache and does not say for how long is there for five minutes.
fn tokens(usage: &Value) -> Tokens {
    let count = |value: &Value| value.as_u64().unwrap_or(0);
    let (both, parts) = (count(&usage["cache_creation_input_tokens"]), &usage["cache_creation"]);
    let hour = count(&parts["ephemeral_1h_input_tokens"]);
    Tokens {
        input: count(&usage["input_tokens"]),
        output: count(&usage["output_tokens"]),
        cache_read: count(&usage["cache_read_input_tokens"]),
        cache_write_5m: parts["ephemeral_5m_input_tokens"].as_u64().unwrap_or(both.saturating_sub(hour)),
        cache_write_1h: hour,
    }
}
