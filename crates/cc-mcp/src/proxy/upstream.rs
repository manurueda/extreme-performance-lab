//! One server that is alive, and everybody who shares it.
//!
//! A single task has all of its state and takes one thing after another, so there is nothing to lock and no order to get
//! wrong. Requests get a number of ours on the way in and their own name back on the way out. Whatever a server says is
//! given to whoever it is for, and if nobody can know who that is, to nobody.
//!
//! If somebody has said that it can, a server has several processes. Then a use of a tool, a resource or a prompt goes to
//! one that is free, and everything else to the first one: lists, subscriptions, and what a client says about itself. The
//! others start when they are needed, and nobody waits for them. Whoever has asked something back in the new age gets the
//! answer in the same process.

use super::{Identity, ServerStatus, Shared};
use crate::process::{Incoming, LARGEST, Process, Start};
use crate::protocol::{Era, META_CAPABILITIES, META_CLIENT, META_SUBSCRIPTION, META_VERSION, MODERN, us};
use crate::queue::{self, ROOM, Weight};
use crate::rpc::{Failure, Id, Kind, Message, Raw, canonical_raw, code, field, fields, raw};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::task::Poll;
use std::time::{Duration, Instant};
use tokio::sync::{Notify, oneshot};
use tokio::time::Instant as When;

/// How many requests can wait for one server.
const MOST_WAITING: usize = 4096;
/// How large the cache of one server can be.
const CACHE: usize = 32 * 1024 * 1024;
/// If it ends so many times in this time, it rests for as long.
const DEATHS: usize = 3;
const REST: Duration = Duration::from_secs(30);
/// What any process of a server can be asked. The place in a list, a subscription or a log is of one of them.
const ANYWHERE: [&str; 4] = ["tools/call", "resources/read", "prompts/get", "completion/complete"];
/// How long we believe that a server is of the old age. If somebody updates it, that is the longest that it takes to see.
const OLD: Duration = Duration::from_secs(600);

/// The way to a client.
#[derive(Clone)]
pub struct Out {
    /// Lines for it.
    pub lines: queue::Sender<Vec<u8>>,
    /// To hang up on one that does not read them.
    pub hang_up: Arc<Notify>,
}

/// Something that happens to a server.
pub enum Happens {
    /// Somebody wants to speak with it. What it says to them goes there.
    Attach { session: u64, out: Out },
    /// They say something.
    Says { session: u64, message: Box<Message> },
    /// They have gone.
    Detach { session: u64 },
    /// Somebody wants to know how it is.
    Status(oneshot::Sender<ServerStatus>),
    /// Everything ends.
    Stop(oneshot::Sender<()>),
}

impl Weight for Happens {
    fn weight(&self) -> usize {
        match self {
            Self::Says { message, .. } => message.weight(),
            _ => 1,
        }
    }
}

/// Which conversation a process is having.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Talk {
    /// There is none: every request stands on its own.
    Modern,
    /// The one that began with this version, and with this said by the client if the process is only for it.
    Legacy {
        /// The revision that was asked for.
        version: String,
        /// The parameters of `initialize`, as they came.
        params: Option<String>,
    },
}

/// Starts the task of a server. It ends by itself when nobody has been there for a while, and `gone` is called then: it
/// says whether it may.
pub fn spawn(
    identity: Identity,
    talk: Talk,
    config: Shared,
    gone: impl Fn(&queue::Receiver<Happens>) -> bool + Send + 'static,
) -> queue::Sender<Happens> {
    let (tell, happens) = queue::channel(4096);
    let upstream = Upstream::new(identity, talk, config);
    tokio::spawn(upstream.run(happens, gone));
    tell
}

/// A process, the way to its input, and what it says.
type Running = (Process, queue::Sender<Vec<u8>>, queue::Receiver<Incoming>);

/// One of the processes of a server.
#[derive(Default)]
struct Member {
    process: Option<Running>,
    ready: Ready,
    starts: u64,
    deaths: VecDeque<Instant>,
}

/// The one that everything goes to if there is no reason for another one.
const FIRST: usize = 0;

struct Upstream {
    identity: Identity,
    talk: Talk,
    config: Shared,
    members: Vec<Member>,
    /// Which process has asked something back, by what it wants to hear again. The oldest go first.
    issued: VecDeque<(String, usize)>,
    sessions: HashMap<u64, Out>,
    waiting: HashMap<u64, Waiting>,
    next: u64,
    /// What came before the first process was ready.
    early: VecDeque<(u64, Message)>,
    /// What the server has asked the only client that it has.
    asked: HashSet<Id>,
    /// Which sessions want to hear about each resource.
    subscribed: BTreeMap<String, HashSet<u64>>,
    cache: Cache,
    /// It said this to `server/discover`, or ended when it heard it, so it is of the old age. Until when we believe it.
    old: Option<(Failure, Instant)>,
    about: ServerStatus,
}

/// Whether a process can be asked. In the new age the first one can from the first moment.
#[derive(Default)]
enum Ready {
    #[default]
    No,
    /// `initialize` has gone with this number, or `server/discover` to one more process. Nobody asks it before it answers.
    Soon(u64, When),
    /// The server has said this to `initialize`. In the new age there is no such thing.
    Yes(Option<Raw>),
}

/// A request that has gone to the server.
struct Waiting {
    session: u64,
    /// Which process has it.
    member: usize,
    /// As the client calls it.
    id: Id,
    method: String,
    /// What the client calls its progress.
    token: Option<Raw>,
    /// Where to keep the answer.
    keep: Option<(String, Duration)>,
    /// The same request, to ask it once more if the server ends. Only for what changes nothing.
    again: Option<Message>,
}

impl Upstream {
    fn new(identity: Identity, talk: Talk, config: Shared) -> Self {
        let members = (0..config.processes.max(1)).map(|_| Member::default()).collect();
        Self {
            identity,
            talk,
            config,
            members,
            issued: VecDeque::new(),
            sessions: HashMap::new(),
            waiting: HashMap::new(),
            next: 1,
            early: VecDeque::new(),
            asked: HashSet::new(),
            subscribed: BTreeMap::new(),
            cache: Cache::default(),
            old: None,
            about: ServerStatus::default(),
        }
    }

    async fn run(mut self, mut happens: queue::Receiver<Happens>, gone: impl Fn(&queue::Receiver<Happens>) -> bool) {
        let idle = Duration::from_secs(self.config.idle_seconds);
        let mut empty_since = When::now();
        let mut turn = 0usize;
        loop {
            turn = turn.wrapping_add(1);
            let alone = self.sessions.is_empty();
            let limits = self.members.iter().enumerate().filter_map(|(which, one)| match one.ready {
                Ready::Soon(_, limit) => Some((limit, which)),
                _ => None,
            });
            let starting = limits.min();
            let until = starting.map_or(empty_since + idle, |(limit, _)| limit);
            let clock = alone || starting.is_some();
            tokio::select! {
                next = happens.recv() => match next {
                    Some(Happens::Attach { session, out }) => {
                        self.sessions.insert(session, out);
                    }
                    Some(Happens::Says { session, message }) => self.says(session, *message),
                    Some(Happens::Detach { session }) => {
                        self.detach(session);
                        if self.sessions.is_empty() {
                            empty_since = When::now();
                            if self.identity.only.is_some() {
                                // It was for one, and that one has gone.
                                gone(&happens);
                                return self.stop().await;
                            }
                        }
                    }
                    Some(Happens::Status(tell)) => drop(tell.send(self.status())),
                    Some(Happens::Stop(done)) => {
                        self.stop().await;
                        let _ = done.send(());
                        return;
                    }
                    None => return self.stop().await,
                },
                (which, line) = next_line(&mut self.members, turn) => match line {
                    Incoming::Line(line) => self.heard(which, &line),
                    Incoming::End(why) => self.died(which, &why),
                },
                () = tokio::time::sleep_until(until), if clock => {
                    if let Some((_, which)) = starting {
                        let limit = self.config.start_seconds;
                        self.died(which, &format!("it was not ready in {limit} s"));
                    } else if gone(&happens) {
                        return self.stop().await;
                    } else {
                        empty_since = When::now();
                    }
                }
            }
        }
    }

    fn status(&self) -> ServerStatus {
        let processes: Vec<u32> = self.members.iter().filter_map(|one| one.process.as_ref()?.0.number()).collect();
        ServerStatus {
            server: self.identity.server.clone(),
            era: match self.talk {
                Talk::Modern => Era::Modern.name().to_owned(),
                Talk::Legacy { .. } => Era::Legacy.name().to_owned(),
            },
            process: processes.first().copied(),
            processes,
            sessions: self.sessions.len() as u64,
            private: self.identity.only.is_some(),
            waiting: self.waiting.len() as u64,
            ..self.about.clone()
        }
    }

    async fn stop(&mut self) {
        let all = self.members.iter_mut().filter_map(|one| one.process.take());
        futures_util::future::join_all(all.map(|(process, input, _)| {
            drop(input);
            process.stop()
        }))
        .await;
    }

    // --- What clients say.

    fn says(&mut self, session: u64, message: Message) {
        match message.kind() {
            Some(Kind::Request(id)) => self.asks(session, id, message),
            Some(Kind::Notification) => self.tells(session, &message),
            Some(Kind::Answer(Some(id))) => {
                // Only a server with one client asks, so this can only be the right one.
                if self.asked.remove(&id) {
                    self.send(FIRST, &message);
                }
            }
            Some(Kind::Answer(None)) | None => {}
        }
    }

    fn asks(&mut self, session: u64, id: Id, message: Message) {
        let method = message.method.clone().unwrap_or_default();
        if self.waiting.len() + self.early.len() >= MOST_WAITING {
            return self.refuse(session, id, Failure::new(code::BUSY, "too many requests wait for this server"));
        }
        if let Some((no, until)) = &self.old {
            if method == "server/discover" && *until > Instant::now() {
                let no = no.clone();
                return self.refuse(session, id, no);
            }
            self.old = None;
        }
        let member = self.choose(&message);
        if let Err(why) = self.start(member) {
            let why = format!("the server {} cannot be used: {why}", self.identity.server);
            return self.refuse(session, id, Failure::new(code::SERVER_DOWN, why));
        }
        let hello = match &self.members[member].ready {
            Ready::Yes(hello) => hello.clone(),
            _ => {
                let waits: usize = self.early.iter().map(|(_, early)| early.weight()).sum();
                if waits + message.weight() > ROOM {
                    let failure = Failure::new(code::BUSY, "too much waits for this server to be ready");
                    return self.refuse(session, id, failure);
                }
                return self.early.push_back((session, message));
            }
        };
        match (method.as_str(), &self.talk) {
            ("initialize", Talk::Legacy { .. }) => {
                if let Some(hello) = hello {
                    self.give(session, &Message::answer(id, hello));
                }
                return;
            }
            ("ping", Talk::Legacy { .. }) => return self.give(session, &Message::answer(id, raw(&json!({})))),
            ("resources/subscribe" | "resources/unsubscribe", Talk::Legacy { .. }) => {
                let uri: String = field(message.params.as_ref(), "uri").unwrap_or_default();
                let who = self.subscribed.entry(uri.clone()).or_default();
                let before = who.len();
                if method == "resources/subscribe" {
                    who.insert(session)
                } else {
                    who.remove(&session)
                };
                let first = before == 0 && who.len() == 1;
                let last = before == 1 && who.is_empty();
                if who.is_empty() {
                    self.subscribed.remove(&uri);
                }
                // The server only has to know about the first one and the last one.
                if !first && !last {
                    return self.give(session, &Message::answer(id, raw(&json!({}))));
                }
            }
            // With several, nobody hears the log, because nobody knows whose it is. And one process of many is not all.
            ("logging/setLevel", Talk::Legacy { .. }) if self.sessions.len() > 1 || self.members.len() > 1 => {
                return self.give(session, &Message::answer(id, raw(&json!({}))));
            }
            _ => {}
        }
        let keep = self.can_be_kept(&message);
        if let Some((key, _)) = &keep
            && let Some(kept) = self.cache.get(key)
        {
            self.about.cached += 1;
            return self.give(session, &Message::answer(id, kept));
        }
        let safe = keep.is_some()
            || matches!(
                method.as_str(),
                "server/discover" | "tools/list" | "prompts/list" | "resources/list" | "resources/templates/list"
            );
        self.pass(session, member, id, message, keep, safe);
        self.one_more();
    }

    /// Which process hears this. It is always one that can be asked now, or the first one.
    fn choose(&self, message: &Message) -> usize {
        let method = message.method.as_deref().unwrap_or_default();
        if self.members.len() == 1 || !ANYWHERE.contains(&method) {
            return FIRST;
        }
        let ready = |which: &usize| matches!(self.members[*which].ready, Ready::Yes(_));
        // It goes on with something that one of them began.
        if let Some(state) = field::<String>(message.params.as_ref(), "requestState")
            && let Some((_, which)) = self.issued.iter().rev().find(|(issued, _)| *issued == state)
            && ready(which)
        {
            return *which;
        }
        let load = self.load();
        (0..self.members.len()).filter(ready).min_by_key(|which| load[*which]).unwrap_or(FIRST)
    }

    /// How many requests each process has. One that only listens gives no work.
    fn load(&self) -> Vec<usize> {
        let mut load = vec![0; self.members.len()];
        for one in self.waiting.values().filter(|one| one.method != "subscriptions/listen") {
            load[one.member] += 1;
        }
        load
    }

    /// Starts another process if there is more to do than processes. Whoever has asked does not wait for it, and if it
    /// cannot be started the others go on.
    fn one_more(&mut self) {
        if self.members.len() == 1 {
            return;
        }
        let there = self.members.iter().filter(|one| one.process.is_some()).count();
        if there < self.load().iter().sum::<usize>()
            && let Some(which) = self.members.iter().position(|one| one.process.is_none())
        {
            let _ = self.start(which);
        }
    }

    /// Gives a request to a process with a number of ours.
    fn pass(
        &mut self,
        session: u64,
        member: usize,
        id: Id,
        message: Message,
        keep: Option<(String, Duration)>,
        safe: bool,
    ) {
        let number = self.next;
        self.next += 1;
        let again = safe.then(|| message.clone());
        let mut message = message;
        let token = message.params.as_mut().and_then(|params| replace_token(params, number));
        let method = message.method.clone().unwrap_or_default();
        message.id = Some(number.into());
        self.waiting.insert(number, Waiting { session, member, id, method, token, keep, again });
        self.about.requests += 1;
        if !self.send(member, &message)
            && let Some(waiting) = self.waiting.remove(&number)
        {
            self.refuse(session, waiting.id, Failure::new(code::BUSY, "the server does not read what it is asked"));
        }
    }

    fn tells(&mut self, session: u64, message: &Message) {
        match message.method.as_deref() {
            Some("notifications/cancelled") => {
                let Some(id) = field::<Id>(message.params.as_ref(), "requestId") else { return };
                self.early.retain(|(whose, early)| *whose != session || early.id.as_ref() != Some(&id));
                let found = self.waiting.iter().find(|(_, one)| one.session == session && one.id == id);
                if let Some(number) = found.map(|(number, _)| *number) {
                    self.cancel(number);
                }
            }
            // We have said that already, and it is only said once.
            Some("notifications/initialized") => {}
            // Whatever else a client tells is about itself, and a server with several would take it for all.
            _ if self.identity.only.is_some() => {
                self.send(FIRST, message);
            }
            _ => {}
        }
    }

    fn cancel(&mut self, number: u64) {
        let Some(one) = self.waiting.remove(&number) else { return };
        let params = json!({"requestId": number});
        self.send(one.member, &Message::notification("notifications/cancelled", Some(raw(&params))));
    }

    fn detach(&mut self, session: u64) {
        self.sessions.remove(&session);
        self.early.retain(|(whose, _)| *whose != session);
        let own: Vec<u64> =
            self.waiting.iter().filter(|(_, one)| one.session == session).map(|(number, _)| *number).collect();
        for number in own {
            self.cancel(number);
        }
        let mut left = Vec::new();
        self.subscribed.retain(|uri, who| {
            if who.remove(&session) && who.is_empty() {
                left.push(uri.clone());
            }
            !who.is_empty()
        });
        for uri in left {
            // Nobody waits for the answer.
            let number = self.next;
            self.next += 1;
            let params = raw(&json!({"uri": uri}));
            self.send(FIRST, &Message::request(number, "resources/unsubscribe", Some(params)));
        }
    }

    /// How to keep the answer of this request, if somebody said that it can be.
    fn can_be_kept(&self, message: &Message) -> Option<(String, Duration)> {
        if message.method.as_deref() != Some("tools/call") || self.config.cache.is_empty() {
            return None;
        }
        let params = fields(message.params.as_ref()?);
        let tool: String = serde_json::from_str(params.get("name")?.get()).ok()?;
        let seconds = *self.config.cache.get(&tool)?;
        // An answer to a question of the server is about one conversation.
        if params.contains_key("inputResponses") || params.contains_key("requestState") {
            return None;
        }
        // The identity is not in the key because each identity has its own cache. The version of the server is not either:
        // when the process changes, the cache is empty.
        let arguments = canonical_raw(params.get("arguments")?)?;
        let capabilities = match params.get("_meta").and_then(|meta| fields(meta).remove(META_CAPABILITIES)) {
            Some(all) => canonical_raw(&all)?,
            None => String::new(),
        };
        let key = format!("{}\n{arguments}\n{capabilities}", json!(tool));
        Some((key, Duration::from_secs(seconds)))
    }

    // --- The process.

    /// Starts this process if it is not there.
    fn start(&mut self, which: usize) -> Result<(), String> {
        let member = &mut self.members[which];
        if member.process.is_some() {
            return Ok(());
        }
        while member.deaths.front().is_some_and(|death| death.elapsed() > REST) {
            member.deaths.pop_front();
        }
        if member.deaths.len() >= DEATHS {
            return Err(format!("it has ended {DEATHS} times in {} s, so it rests", REST.as_secs()));
        }
        let start = Start {
            command: self.identity.command.clone(),
            args: self.identity.args.clone(),
            env: self.identity.env.clone(),
            only_these: true,
            folder: Some(self.identity.folder.clone()),
            largest: LARGEST,
        };
        let (process, lines) = Process::start(&start).map_err(|problem| {
            member.deaths.push_back(Instant::now());
            problem.to_string()
        })?;
        let input = process.input();
        member.process = Some((process, input, lines));
        member.starts += 1;
        self.about.starts += 1;
        let limit = When::now() + Duration::from_secs(self.config.start_seconds);
        let ready = match self.talk.clone() {
            Talk::Modern if which == FIRST => Ready::Yes(None),
            // Nobody needs one more until it works, so it is asked something first.
            Talk::Modern => {
                let number = self.next;
                self.next += 1;
                let meta = json!({META_VERSION: MODERN, META_CAPABILITIES: {}, META_CLIENT: us()});
                let params = raw(&json!({"_meta": meta}));
                self.send(which, &Message::request(number, "server/discover", Some(params)));
                Ready::Soon(number, limit)
            }
            Talk::Legacy { version, params } => {
                let number = self.next;
                self.next += 1;
                let params = params.and_then(|params| serde_json::value::RawValue::from_string(params).ok());
                // One that is shared hears that its clients can do nothing: it would not know whom to ask.
                let params = params.unwrap_or_else(|| {
                    raw(&json!({"protocolVersion": version, "capabilities": {}, "clientInfo": us()}))
                });
                self.send(which, &Message::request(number, "initialize", Some(params)));
                Ready::Soon(number, limit)
            }
        };
        self.members[which].ready = ready;
        Ok(())
    }

    /// Whether it could be sent. It cannot if the server has stopped reading.
    fn send(&self, which: usize, message: &Message) -> bool {
        self.members[which].process.as_ref().is_some_and(|(_, input, _)| input.try_send(message.line()).is_ok())
    }

    /// A process has ended. What was safe is asked again to the next one, and of the rest nobody knows what was done.
    fn died(&mut self, which: usize, why: &str) {
        let member = &mut self.members[which];
        let Some((process, input, _)) = member.process.take() else { return };
        drop(input);
        let words = process.last_words();
        let was_ready = matches!(std::mem::take(&mut member.ready), Ready::Yes(_));
        // It can have closed only its output, and it can have children.
        drop(process);
        member.deaths.push_back(Instant::now());
        self.asked.clear();
        self.cache = Cache::default();
        self.issued.retain(|(_, member)| *member != which);
        let words = if words.is_empty() { String::new() } else { format!(". Its last words: {words}") };
        let why = format!("the server {}: {why}{words}", self.identity.server);
        let mut waiting: Vec<(u64, Waiting)> = self.waiting.extract_if(|_, one| one.member == which).collect();
        waiting.sort_unstable_by_key(|(number, _)| *number);
        let mut again = VecDeque::new();
        for (_, one) in waiting {
            // One of the old age that ends when it hears a question of the new one. Whoever asks takes this for a no.
            let probe = one.method == "server/discover";
            match one.again {
                Some(message) if !probe && self.sessions.contains_key(&one.session) => {
                    again.push_back((one.session, message));
                }
                _ if probe => {
                    let no = Failure::new(code::METHOD_NOT_FOUND, why.clone());
                    self.old = Some((no.clone(), Instant::now() + OLD));
                    self.refuse(one.session, one.id, no);
                }
                _ => {
                    let failure = Failure::new(code::SERVER_LOST, format!("{why}. Nobody knows what it did"));
                    self.refuse(one.session, one.id, failure.with(json!({"outcome": "unknown"})));
                }
            }
        }
        if which != FIRST {
            // The others go on, and what was safe goes to one of them.
            for (session, message) in again {
                if let Some(id) = message.id.clone() {
                    self.asks(session, id, message);
                }
            }
        } else if was_ready {
            // Who wanted to hear about something still does, and the next server does not know.
            again.append(&mut self.early);
            self.early = again;
            if !self.early.is_empty() || !self.subscribed.is_empty() {
                match self.start(FIRST) {
                    Ok(()) if matches!(self.members[FIRST].ready, Ready::Yes(_)) => self.is_ready(FIRST),
                    Ok(()) => {}
                    Err(problem) => self.nobody(&problem),
                }
            }
        } else {
            self.nobody(&why);
        }
    }

    /// There is no server for those who wait for one.
    fn nobody(&mut self, why: &str) {
        for (session, message) in std::mem::take(&mut self.early) {
            if let Some(id) = message.id {
                self.refuse(session, id, Failure::new(code::SERVER_DOWN, why));
            }
        }
    }

    /// This process can be asked now.
    fn is_ready(&mut self, which: usize) {
        if which != FIRST {
            // What waits is already with another one, and the lists are always of the first one.
            return;
        }
        if matches!(self.talk, Talk::Legacy { .. }) && self.members[FIRST].starts > 1 {
            for uri in self.subscribed.keys().cloned().collect::<Vec<_>>() {
                let number = self.next;
                self.next += 1;
                let params = raw(&json!({"uri": uri}));
                self.send(FIRST, &Message::request(number, "resources/subscribe", Some(params)));
            }
            // It can be another version, with other tools.
            let changed = Message::notification("notifications/tools/list_changed", None);
            self.everybody(&changed);
        }
        for (session, message) in std::mem::take(&mut self.early) {
            if self.sessions.contains_key(&session)
                && let Some(id) = message.id.clone()
            {
                self.asks(session, id, message);
            }
        }
    }

    // --- What the server says.

    fn heard(&mut self, which: usize, line: &[u8]) {
        let Ok(messages) = Message::read(line) else {
            self.about.for_nobody += 1;
            return;
        };
        for message in messages {
            match message.kind() {
                Some(Kind::Answer(Some(id))) => self.answers(which, &id, message),
                Some(Kind::Request(id)) => self.is_asked(which, id, &message),
                Some(Kind::Notification) => self.is_told(which, message),
                Some(Kind::Answer(None)) | None => self.about.for_nobody += 1,
            }
        }
    }

    fn answers(&mut self, which: usize, id: &Id, mut message: Message) {
        let number = id.number();
        if let (Ready::Soon(expected, _), Some(number)) = (&self.members[which].ready, number)
            && *expected == number
        {
            match message.result {
                Some(hello) => {
                    self.members[which].ready = Ready::Yes(Some(hello));
                    if matches!(self.talk, Talk::Legacy { .. }) {
                        self.send(which, &Message::notification("notifications/initialized", None));
                    }
                    self.is_ready(which);
                }
                None => {
                    // It speaks, and does not want to. Those who wait hear its reason, and it is started again if they
                    // insist.
                    let failure = message.error.unwrap_or_else(|| Failure::new(code::INTERNAL, "no answer"));
                    let member = &mut self.members[which];
                    member.process = None;
                    member.ready = Ready::No;
                    member.deaths.push_back(Instant::now());
                    if which != FIRST {
                        return;
                    }
                    for (session, early) in std::mem::take(&mut self.early) {
                        if let Some(id) = early.id {
                            self.refuse(session, id, failure.clone());
                        }
                    }
                }
            }
            return;
        }
        // A number that another process has is nothing that this one can answer.
        let own = number.filter(|number| self.waiting.get(number).is_some_and(|one| one.member == which));
        let Some(waiting) = own.and_then(|number| self.waiting.remove(&number)) else {
            // Somebody cancelled it, or it was a question of ours that nobody waits for, or the server makes it up.
            self.about.for_nobody += 1;
            return;
        };
        if let (Some((key, time)), Some(result)) = (waiting.keep, &message.result) {
            let error = field::<bool>(Some(result), "isError").unwrap_or(false);
            let kind: Option<String> = field(Some(result), "resultType");
            if !error && kind.is_none_or(|kind| kind == "complete") {
                self.cache.put(key, result.clone(), time);
            }
        }
        if self.members.len() > 1
            && let Some(state) = field::<String>(message.result.as_ref(), "requestState")
        {
            if self.issued.len() >= MOST_WAITING {
                self.issued.pop_front();
            }
            self.issued.push_back((state, which));
        }
        if waiting.method == "subscriptions/listen"
            && let Some(result) = &mut message.result
        {
            rename_subscription(result, &waiting.id);
        }
        if waiting.method == "server/discover"
            && let Some(no) = message.error.as_ref().filter(|no| no.code != code::UNSUPPORTED_VERSION)
        {
            self.old = Some((no.clone(), Instant::now() + OLD));
            if self.waiting.is_empty() {
                // Nobody will ask this process anything else: the old age has another one.
                self.members[which].process = None;
                self.members[which].ready = Ready::No;
            }
        }
        message.id = Some(waiting.id);
        self.give(waiting.session, &message);
    }

    /// The server wants something from a client.
    fn is_asked(&mut self, which: usize, id: Id, message: &Message) {
        if matches!(self.talk, Talk::Modern) {
            // It may not, and nobody may answer.
            self.about.for_nobody += 1;
            return;
        }
        if message.method.as_deref() == Some("ping") {
            self.send(which, &Message::answer(id, raw(&json!({}))));
            return;
        }
        match self.sessions.keys().next().copied().filter(|_| self.identity.only.is_some()) {
            Some(session) => {
                self.asked.insert(id);
                self.give(session, message);
            }
            None => {
                let failure =
                    Failure::new(code::METHOD_NOT_FOUND, "this server is shared, so it cannot ask its clients")
                        .with(json!({"reason": "set `private = true` for this server"}));
                self.send(which, &Message::refusal(Some(id), failure));
            }
        }
    }

    fn is_told(&mut self, which: usize, mut message: Message) {
        let method = message.method.clone().unwrap_or_default();
        if method == "notifications/tools/list_changed" {
            self.cache = Cache::default();
        }
        let params = message.params.as_ref();
        // Of the new age: it says of which subscription it is.
        let subscription = field::<Raw>(params, "_meta").and_then(|meta| field::<Id>(Some(&meta), META_SUBSCRIPTION));
        if let Some(number) = subscription.as_ref().and_then(Id::number) {
            let Some(waiting) = self.waiting.get(&number) else {
                self.about.for_nobody += 1;
                return;
            };
            let (session, id) = (waiting.session, waiting.id.clone());
            if let Some(params) = &mut message.params {
                rename_subscription(params, &id);
            }
            return self.give(session, &message);
        }
        match method.as_str() {
            "notifications/progress" => {
                let number = field::<Id>(params, "progressToken").and_then(|token| token.number());
                let found = number.and_then(|number| self.waiting.get(&number));
                let Some((session, token)) = found.and_then(|one| Some((one.session, one.token.clone()?))) else {
                    self.about.for_nobody += 1;
                    return;
                };
                if let Some(params) = &mut message.params {
                    let mut all = fields(params);
                    all.insert("progressToken".to_owned(), token);
                    *params = raw(&all);
                }
                self.give(session, &message);
            }
            "notifications/cancelled" => {
                let number = field::<Id>(params, "requestId").and_then(|id| id.number());
                let Some(waiting) = number.and_then(|number| self.waiting.remove(&number)) else { return };
                let mut all = message.params.as_deref().map(fields).unwrap_or_default();
                all.insert("requestId".to_owned(), raw(&waiting.id));
                message.params = Some(raw(&all));
                self.give(waiting.session, &message);
            }
            "notifications/resources/updated" => {
                let uri: String = field(params, "uri").unwrap_or_default();
                for session in self.subscribed.get(&uri).cloned().unwrap_or_default() {
                    self.give(session, &message);
                }
            }
            "notifications/tools/list_changed"
            | "notifications/prompts/list_changed"
            | "notifications/resources/list_changed"
                if matches!(self.talk, Talk::Legacy { .. }) =>
            {
                // Each process says it, and the lists that clients see are those of the first one.
                if which == FIRST {
                    self.everybody(&message);
                }
            }
            // The log, or something that we do not know. It does not say whose it is, and it can have in it what somebody
            // else has asked.
            _ => match self.sessions.keys().next().copied().filter(|_| self.sessions.len() == 1) {
                Some(session) => self.give(session, &message),
                None => self.about.for_nobody += 1,
            },
        }
    }

    // --- Back to the clients.

    fn everybody(&mut self, message: &Message) {
        for session in self.sessions.keys().copied().collect::<Vec<_>>() {
            self.give(session, message);
        }
    }

    fn refuse(&mut self, session: u64, id: Id, failure: Failure) {
        self.give(session, &Message::refusal(Some(id), failure));
    }

    /// Gives a message to a client. One that does not read does not stop the others: it loses its connection.
    fn give(&mut self, session: u64, message: &Message) {
        let Some(one) = self.sessions.get(&session) else { return };
        if one.lines.try_send(message.line()).is_err() {
            one.hang_up.notify_one();
            self.detach(session);
        }
    }
}

/// The next line of any of the processes, and of which one it is. While there is none, never.
/// Each time another one is looked at first, so that one that never stops does not silence the others.
async fn next_line(members: &mut [Member], turn: usize) -> (usize, Incoming) {
    std::future::poll_fn(|cx| {
        for step in 0..members.len() {
            let which = (turn + step) % members.len();
            let Some((_, _, lines)) = &mut members[which].process else { continue };
            if let Poll::Ready(line) = lines.poll_recv(cx) {
                return Poll::Ready((which, line.unwrap_or_else(|| Incoming::End("it has ended".to_owned()))));
            }
        }
        Poll::Pending
    })
    .await
}

/// Puts a number of ours in place of what the client calls its progress, and gives what it was.
fn replace_token(params: &mut Raw, number: u64) -> Option<Raw> {
    if !params.get().contains("progressToken") {
        return None;
    }
    let mut all = fields(params);
    let mut meta = fields(all.get("_meta")?);
    let token = meta.insert("progressToken".to_owned(), raw(&number))?;
    all.insert("_meta".to_owned(), raw(&meta));
    *params = raw(&all);
    Some(token)
}

/// Puts back what the client calls its subscription.
fn rename_subscription(within: &mut Raw, id: &Id) {
    let mut all = fields(within);
    let mut meta = all.get("_meta").map(|meta| fields(meta)).unwrap_or_default();
    if meta.contains_key(META_SUBSCRIPTION) {
        meta.insert(META_SUBSCRIPTION.to_owned(), raw(id));
        all.insert("_meta".to_owned(), raw(&meta));
        *within = raw(&all);
    }
}

/// Answers that can be given again. The oldest go first when there are too many.
#[derive(Default)]
struct Cache {
    all: HashMap<String, (Raw, Instant)>,
    order: VecDeque<String>,
    bytes: usize,
}

impl Cache {
    fn get(&mut self, key: &str) -> Option<Raw> {
        let (answer, until) = self.all.get(key)?;
        if *until > Instant::now() {
            return Some(answer.clone());
        }
        self.remove(key);
        None
    }

    fn put(&mut self, key: String, answer: Raw, time: Duration) {
        let bytes = key.len() + answer.get().len();
        if bytes > CACHE / 8 {
            return;
        }
        self.remove(&key);
        while self.bytes + bytes > CACHE
            && let Some(oldest) = self.order.front().cloned()
        {
            self.remove(&oldest);
        }
        self.bytes += bytes;
        self.order.push_back(key.clone());
        self.all.insert(key, (answer, Instant::now() + time));
    }

    fn remove(&mut self, key: &str) {
        if let Some((answer, _)) = self.all.remove(key) {
            self.bytes -= key.len() + answer.get().len();
            self.order.retain(|one| one != key);
        }
    }
}

/// Whether a message belongs to the new age, by what it says itself.
pub fn is_modern(message: &Message) -> bool {
    message.method.as_deref() == Some("server/discover")
        || crate::protocol::modern_version(message.params.as_ref()).is_some_and(|version| version.as_str() >= MODERN)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(text: &str) -> Raw {
        serde_json::value::RawValue::from_string(text.to_owned()).unwrap()
    }

    #[test]
    fn only_the_token_changes() {
        let mut params =
            some(r#"{"name":"a","arguments":{"n":1.00,"progressToken":3},"_meta":{"x":{},"progressToken":"mine"}}"#);
        assert_eq!(replace_token(&mut params, 7).unwrap().get(), r#""mine""#);
        assert_eq!(
            params.get(),
            r#"{"_meta":{"progressToken":7,"x":{}},"arguments":{"n":1.00,"progressToken":3},"name":"a"}"#
        );
        let mut without = some(r#"{"name":"progressToken"}"#);
        assert!(replace_token(&mut without, 7).is_none());
        let mut fresh = some(r#"{"name":"progressToken","_meta":{"y":1}}"#);
        assert!(replace_token(&mut fresh, 7).is_none());
        assert_eq!(fresh.get(), r#"{"name":"progressToken","_meta":{"y":1}}"#);
    }

    fn upstream(more: &str) -> Upstream {
        let text = format!("[servers.a]\ncommand = '/no/such'\n{more}");
        let config: crate::proxy::Config = toml::from_str(&text).unwrap();
        let identity = Identity {
            server: "a".into(),
            command: "/no/such".into(),
            args: Vec::new(),
            env: BTreeMap::new(),
            folder: "/".into(),
            only: None,
        };
        Upstream::new(identity, Talk::Modern, config.server("a").unwrap().clone())
    }

    #[test]
    fn what_belongs_to_one_process_stays_with_it() {
        let mut upstream = upstream("processes = 3");
        let wait = |member| Waiting {
            session: 1,
            member,
            id: 1u64.into(),
            method: "tools/call".into(),
            token: None,
            keep: None,
            again: None,
        };
        let ask = |method: &str, params: &str| Message::request(1u64, method, Some(some(params)));
        // Nobody is there, and then all are.
        assert_eq!(upstream.choose(&ask("tools/call", "{}")), FIRST);
        upstream.members.iter_mut().for_each(|one| one.ready = Ready::Yes(None));
        upstream.waiting.insert(7, wait(0));
        upstream.waiting.insert(8, wait(2));
        for method in ANYWHERE {
            assert_eq!(upstream.choose(&ask(method, "{}")), 1, "{method}");
        }
        for method in ["tools/list", "resources/subscribe", "subscriptions/listen", "logging/setLevel", "else"] {
            assert_eq!(upstream.choose(&ask(method, "{}")), FIRST, "{method}");
        }
        // Whoever asked something back hears the answer, although it has more to do.
        upstream.issued.push_back(("mine".into(), 2));
        assert_eq!(upstream.choose(&ask("tools/call", r#"{"requestState": "mine"}"#)), 2);
        assert_eq!(upstream.choose(&ask("tools/call", r#"{"requestState": "of nobody"}"#)), 1);
        upstream.members[2].ready = Ready::No;
        assert_eq!(upstream.choose(&ask("tools/call", r#"{"requestState": "mine"}"#)), 1);
    }

    #[tokio::test]
    async fn whoever_does_not_read_is_hung_up_and_the_others_go_on() {
        let mut upstream = upstream("");
        // Room for many messages, and for two like these.
        let client = || {
            let (lines, heard) = queue::with_room(1000, 1000);
            (Out { lines, hang_up: Arc::default() }, heard)
        };
        let ((stuck, _never_read), (reads, mut heard)) = (client(), client());
        upstream.sessions.insert(1, stuck.clone());
        upstream.sessions.insert(2, reads);
        let message = Message::answer(7u64.into(), raw(&"x".repeat(400)));
        for round in 1..=5 {
            upstream.give(1, &message);
            upstream.give(2, &message);
            assert_eq!(heard.recv().await, Some(message.line()));
            assert_eq!(upstream.sessions.contains_key(&1), round <= 2, "{round}");
        }
        tokio::time::timeout(Duration::from_secs(20), stuck.hang_up.notified()).await.unwrap();
        assert!(upstream.sessions.contains_key(&2));
    }

    #[test]
    fn the_cache_forgets() {
        let mut cache = Cache::default();
        let minute = Duration::from_secs(60);
        cache.put("a".into(), some("1"), minute);
        assert_eq!(cache.get("a").unwrap().get(), "1");
        assert!(cache.get("b").is_none());
        cache.put("b".into(), some("1"), Duration::ZERO);
        assert!(cache.get("b").is_none());
        cache.put("a".into(), some("22"), minute);
        assert_eq!((cache.bytes, cache.order.len()), (3, 1));
        let large = some(&format!("\"{}\"", "x".repeat(CACHE / 9)));
        for n in 0..20 {
            cache.put(format!("k{n}"), large.clone(), minute);
        }
        assert!(cache.bytes <= CACHE && cache.get("k19").is_some() && cache.get("k0").is_none());
        cache.put("huge".into(), some(&format!("\"{}\"", "x".repeat(CACHE))), minute);
        assert!(cache.get("huge").is_none());
    }
}
