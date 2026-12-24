//! A client of MCP that speaks both ages of the protocol, over a program or over HTTP.
//!
//! Every request has a limit, every answer has a size, and whoever stops waiting says so to the server. Nothing is asked
//! twice, apart from what cannot have been done: a connection that never was, or a session that the server had already
//! forgotten.

use crate::config::{Server, Transport};
use crate::http::{self, Http, Sending, reply_to};
use crate::process::{Ending, Incoming, LARGEST, Process, Start};
use crate::protocol::{Era, LEGACY, MODERN, Tool, meta, us};
use crate::queue;
use crate::rpc::{Failure, Id, Kind, Message, Raw, code, field, object, raw};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

/// No list has more pages, nor more things in it.
const PAGES: usize = 200;
const THINGS: usize = 20_000;
/// How many times a server can say "ask me again" before it answers.
const ROUNDS: usize = 5;

/// Why there is no answer.
#[derive(Debug, Clone, thiserror::Error)]
pub enum Problem {
    /// It did not come in time.
    #[error("no answer in {:.1} s", .0.as_secs_f64())]
    TimedOut(Duration),
    /// Nobody was there, so nothing was asked.
    #[error("it cannot be reached: {0}")]
    NotReached(String),
    /// The server or the connection ended meanwhile. Nobody knows what was done.
    #[error("lost: {0}")]
    Lost(String),
    /// The server says that it failed.
    #[error("{0}")]
    Refused(Failure),
    /// The server says so with a status of HTTP.
    #[error("HTTP {status}{}", .failure.as_ref().map(|failure| format!(", {failure}")).unwrap_or_default())]
    Http {
        /// The status.
        status: u16,
        /// The error of the protocol that came with it.
        failure: Option<Failure>,
    },
    /// What came is not what the protocol says.
    #[error("{0}")]
    Invalid(String),
}

impl Problem {
    /// A few words for a table, always the same for the same kind of problem.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::TimedOut(_) => "timed out",
            Self::NotReached(_) => "not reached",
            Self::Lost(_) => "lost",
            Self::Refused(_) => "protocol error",
            Self::Http { .. } => "http error",
            Self::Invalid(_) => "invalid answer",
        }
    }

    fn failure(&self) -> Option<&Failure> {
        match self {
            Self::Refused(failure) | Self::Http { failure: Some(failure), .. } => Some(failure),
            _ => None,
        }
    }
}

/// How to speak with a server.
#[derive(Debug, Clone)]
pub struct Options {
    /// Which age. Nothing: find out.
    pub era: Option<Era>,
    /// How long it has to be ready.
    pub start: Duration,
    /// How long it has to say whether it is of the new age. One that says nothing is of the old one.
    pub probe: Duration,
    /// How long it has for each request.
    pub request: Duration,
    /// The largest message.
    pub largest: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            era: None,
            start: Duration::from_secs(30),
            probe: Duration::from_secs(10),
            request: Duration::from_secs(60),
            largest: LARGEST,
        }
    }
}

/// A server that has answered.
pub struct Client {
    link: Link,
    next: AtomicU64,
    /// What came without being asked for, or was not as it should: how many times each.
    heard: Arc<Mutex<BTreeMap<String, u64>>>,
    options: Options,
    /// What it said at the beginning.
    pub hello: Hello,
}

/// What a server says about itself at the beginning, and how long it took.
#[derive(Debug, Clone, Serialize)]
pub struct Hello {
    /// The age that we speak with it.
    pub era: Era,
    /// The revision.
    pub version: String,
    /// All the revisions that it says that it has. The old age only says one.
    pub versions: Vec<String>,
    /// Its name.
    pub name: Option<String>,
    /// Its version.
    pub server_version: Option<String>,
    /// What it can do.
    pub capabilities: Value,
    /// What it tells the model. It is not printed.
    #[serde(skip)]
    pub instructions: Option<String>,
    /// From starting it, or connecting, until it answered this.
    pub ready_ms: f64,
}

enum Link {
    Stdio(Box<Stdio>),
    Http(Box<Http>),
}

struct Stdio {
    process: Process,
    input: queue::Sender<Vec<u8>>,
    waiting: Arc<Mutex<Waiting>>,
}

#[derive(Default)]
struct Waiting {
    open: HashMap<u64, Asked>,
    ended: Option<String>,
}

struct Asked {
    tell: oneshot::Sender<Message>,
    /// The server has already heard that nobody wants the answer.
    cancelled: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Stdio {
    fn start(start: &Start, era: Era, heard: Arc<Mutex<BTreeMap<String, u64>>>) -> Result<Self, Problem> {
        let (process, mut incoming) =
            Process::start(start).map_err(|problem| Problem::NotReached(problem.to_string()))?;
        let input = process.input();
        let waiting: Arc<Mutex<Waiting>> = Arc::default();
        let (open, reply) = (waiting.clone(), input.downgrade());
        tokio::spawn(async move {
            while let Some(next) = incoming.recv().await {
                let line = match next {
                    Incoming::Line(line) => line,
                    Incoming::End(why) => {
                        let mut open = lock(&open);
                        open.ended = Some(why);
                        // Whoever waits hears that nobody will answer.
                        open.open.clear();
                        return;
                    }
                };
                let Ok(messages) = Message::read(&line) else {
                    count(&heard, "a line that is no message");
                    continue;
                };
                for message in messages {
                    if let Some(Kind::Answer(id)) = message.kind() {
                        let whose = id.as_ref().and_then(Id::number).and_then(|id| lock(&open).open.remove(&id));
                        match whose {
                            Some(whose) => drop(whose.tell.send(message)),
                            None => count(&heard, "an answer that nobody waits for"),
                        }
                    } else if let Some(answer) = listen(&heard, era, &message)
                        && let Some(reply) = reply.upgrade()
                    {
                        let _ = reply.send(answer.line()).await;
                    }
                }
            }
        });
        Ok(Self { process, input, waiting })
    }

    async fn ask(&self, message: &Message, id: u64) -> Result<Message, Problem> {
        let (tell, answer) = oneshot::channel();
        {
            let mut waiting = lock(&self.waiting);
            if let Some(why) = &waiting.ended {
                return Err(Problem::NotReached(why.clone()));
            }
            waiting.open.insert(id, Asked { tell, cancelled: false });
        }
        let _open = Open { stdio: self, id };
        let sent = self.input.send(message.line()).await;
        let answer = if sent.is_ok() { answer.await.ok() } else { None };
        answer.ok_or_else(|| {
            let why = lock(&self.waiting).ended.clone().unwrap_or_else(|| "it does not listen".to_owned());
            let words = self.process.last_words();
            Problem::Lost(if words.is_empty() { why } else { format!("{why}. Its last words: {words}") })
        })
    }
}

/// A request that somebody waits for. If they stop, the server hears that nobody wants the answer.
struct Open<'a> {
    stdio: &'a Stdio,
    id: u64,
}

impl Drop for Open<'_> {
    fn drop(&mut self) {
        // Whatever was answered is not there any more.
        let left = lock(&self.stdio.waiting).open.remove(&self.id);
        if left.is_some_and(|asked| !asked.cancelled) {
            let _ = self.stdio.input.try_send(cancelled(self.id).line());
        }
    }
}

fn cancelled(id: u64) -> Message {
    let params = json!({"requestId": id, "reason": "nobody waits for it any more"});
    Message::notification("notifications/cancelled", Some(raw(&params)))
}

fn count(heard: &Mutex<BTreeMap<String, u64>>, what: impl Into<String>) {
    let mut heard = lock(heard);
    // A server can make up as many names as it likes.
    let what = what.into();
    if heard.len() < 100 || heard.contains_key(&what) {
        *heard.entry(what).or_default() += 1;
    }
}

/// Writes down what a server says without being asked, and gives what to answer.
fn listen(heard: &Mutex<BTreeMap<String, u64>>, era: Era, message: &Message) -> Option<Message> {
    let method: String = message.method.as_deref().unwrap_or("nothing that makes sense").chars().take(80).collect();
    match message.kind() {
        Some(Kind::Request(_)) if era == Era::Modern => {
            count(heard, format!("a request, that a modern server cannot make: {method}"));
            None
        }
        Some(Kind::Request(_)) => {
            count(heard, format!("asked us: {method}"));
            reply_to(message)
        }
        _ => {
            count(heard, method);
            None
        }
    }
}

/// What came back from a tool.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outcome {
    /// What there is to read.
    pub content: Vec<Value>,
    /// The same for programs. It can be there and be `null`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub structured: Option<Value>,
    /// The tool says that it failed.
    pub is_error: bool,
    /// How large the whole answer was.
    pub bytes: u64,
}

/// All the tools of a server.
#[derive(Debug, Clone, Default)]
pub struct Tools {
    /// Each of them, in the order in which they came.
    pub tools: Vec<Tool>,
    /// What was not as it should.
    pub oddities: Vec<String>,
}

impl Client {
    /// Starts a server, or connects to it, and finds out how to speak with it.
    pub async fn connect(server: &Server, options: &Options) -> Result<Self, Problem> {
        match &server.transport {
            Transport::Stdio { command, args, env, folder } => {
                let start = Start {
                    command: command.clone(),
                    args: args.clone(),
                    env: env.clone(),
                    only_these: false,
                    folder: folder.clone(),
                    largest: options.largest,
                };
                Self::start(&start, options).await
            }
            Transport::Http { url, headers, helper } => {
                if *helper {
                    return Err(Problem::Invalid("its headers come from a program, that we do not run".to_owned()));
                }
                let http = Http::new(url, headers, options.largest)?;
                let client = |http| Self::with(Link::Http(Box::new(http)), options);
                Self::reach(client(http), options).await
            }
            Transport::Other { kind, .. } => Err(Problem::Invalid(format!("we do not speak {kind}"))),
        }
    }

    /// Starts a program.
    pub async fn start(start: &Start, options: &Options) -> Result<Self, Problem> {
        let new = |era| {
            let heard: Arc<Mutex<BTreeMap<String, u64>>> = Arc::default();
            let started = Instant::now();
            let mut client = Self::with(Link::Stdio(Box::new(Stdio::start(start, era, heard.clone())?)), options);
            client.heard = heard;
            Ok::<_, Problem>((client, started))
        };
        if options.era != Some(Era::Legacy) {
            let (mut client, started) = new(Era::Modern)?;
            let limit = if options.era.is_some() { options.start } else { options.probe };
            match client.discover(limit, started).await {
                Ok(()) => return Ok(client),
                Err(Some(problem)) => return Err(problem),
                // Whatever it did with a question that it did not know, the next one starts clean.
                Err(None) if options.era.is_none() => drop(client.close().await),
                Err(None) => return Err(Problem::Invalid("it does not speak the new age of the protocol".to_owned())),
            }
        }
        let (mut client, started) = new(Era::Legacy)?;
        client.initialize(options.start, started).await?;
        Ok(client)
    }

    async fn reach(mut client: Self, options: &Options) -> Result<Self, Problem> {
        let started = Instant::now();
        if options.era != Some(Era::Legacy) {
            match client.discover(options.start, started).await {
                Ok(()) => return Ok(client),
                Err(Some(problem)) => return Err(problem),
                Err(None) if options.era.is_none() => {}
                Err(None) => return Err(Problem::Invalid("it does not speak the new age of the protocol".to_owned())),
            }
        }
        let started = Instant::now();
        match client.initialize(options.start, started).await {
            Ok(()) => Ok(client),
            Err(problem) => {
                let Link::Http(http) = &client.link else { return Err(problem) };
                if matches!(problem, Problem::Http { status: 400 | 404 | 405, .. }) && http.is_the_oldest().await {
                    return Err(Problem::Invalid("it speaks the HTTP of 2024-11-05, which we do not".to_owned()));
                }
                Err(problem)
            }
        }
    }

    fn with(link: Link, options: &Options) -> Self {
        let hello = Hello {
            era: Era::Modern,
            version: MODERN.to_owned(),
            versions: Vec::new(),
            name: None,
            server_version: None,
            capabilities: Value::Null,
            instructions: None,
            ready_ms: 0.0,
        };
        Self { link, next: AtomicU64::new(1), heard: Arc::default(), options: options.clone(), hello }
    }

    /// Asks whether it is of the new age. `Err(None)`: it is not.
    async fn discover(&mut self, limit: Duration, started: Instant) -> Result<(), Option<Problem>> {
        let answer = self.request("server/discover", Map::new(), limit).await;
        let versions: Vec<String> = match &answer {
            Ok(answer) => field(Some(answer), "supportedVersions").unwrap_or_default(),
            Err(problem) => match (problem, problem.failure()) {
                (_, Some(failure)) if failure.code == code::UNSUPPORTED_VERSION => {
                    let supported = failure.data.as_ref().map(|data| data["supported"].clone()).unwrap_or_default();
                    serde_json::from_value(supported).unwrap_or_default()
                }
                // These say something about the server, and nothing about its age.
                (Problem::Http { status: 401 | 403 | 429 | 500.., .. } | Problem::NotReached(_), _) => {
                    return Err(Some(problem.clone()));
                }
                (Problem::TimedOut(_) | Problem::Lost(_), _) if matches!(self.link, Link::Http(_)) => {
                    return Err(Some(problem.clone()));
                }
                _ => return Err(None),
            },
        };
        let modern = versions.iter().any(|version| version == MODERN);
        let answer = match answer {
            Ok(answer) if modern => answer,
            // It knows the question, and has only revisions with a beginning.
            _ if versions.iter().any(|version| LEGACY.contains(&version.as_str())) => return Err(None),
            _ => {
                let known = format!("it only speaks {}, and we do not", versions.join(", "));
                return Err(Some(Problem::Invalid(known)));
            }
        };
        let meta: Value = field(Some(&answer), "_meta").unwrap_or_default();
        let info = &meta[crate::protocol::META_SERVER];
        self.hello = Hello { versions, ready_ms: ms(started), ..hello(Era::Modern, MODERN.to_owned(), info, &answer) };
        Ok(())
    }

    async fn initialize(&mut self, limit: Duration, started: Instant) -> Result<(), Problem> {
        self.hello.era = Era::Legacy;
        if let Link::Http(http) = &self.link {
            http.forget();
        }
        let params = json!({"protocolVersion": LEGACY[0], "capabilities": {}, "clientInfo": us()});
        let answer = self.request("initialize", object(params), limit).await?;
        let version: String = field(Some(&answer), "protocolVersion").unwrap_or_default();
        if !LEGACY.contains(&version.as_str()) {
            return Err(Problem::Invalid(format!("it answers with the revision {version:?}, that we do not speak")));
        }
        let info: Value = field(Some(&answer), "serverInfo").unwrap_or_default();
        let versions = vec![version.clone()];
        self.hello = Hello { versions, ready_ms: ms(started), ..hello(Era::Legacy, version.clone(), &info, &answer) };
        if let Link::Http(http) = &self.link {
            http.agreed(&version);
        }
        self.notify("notifications/initialized", None).await
    }

    async fn notify(&self, method: &str, params: Option<Raw>) -> Result<(), Problem> {
        let message = Message::notification(method, params);
        match &self.link {
            Link::Stdio(stdio) => {
                let sent = stdio.input.send(message.line()).await;
                sent.map_err(|_| Problem::Lost("it does not listen".to_owned()))
            }
            Link::Http(http) => {
                let sending = Sending { message: &message, era: self.hello.era, params: &[] };
                let sent = http.send(&sending, &|_| None);
                let limit = self.options.request;
                tokio::time::timeout(limit, sent).await.map_err(|_| Problem::TimedOut(limit))?.map(drop)
            }
        }
    }

    /// Asks something, once.
    pub async fn request(&self, method: &str, params: Map<String, Value>, limit: Duration) -> Result<Raw, Problem> {
        self.request_with(method, params, limit, &[]).await
    }

    async fn request_with(
        &self,
        method: &str,
        params: Map<String, Value>,
        limit: Duration,
        headers: &[(String, String)],
    ) -> Result<Raw, Problem> {
        let mut again = true;
        let mut params = params;
        for _ in 0..=ROUNDS {
            let answer = match self.once(method, &params, limit, headers).await {
                // The server had forgotten the session, so it has not even looked at the request.
                Err(problem) if again && http::session_is_gone(&problem) && self.in_a_session() => {
                    again = false;
                    self.begin_again().await?;
                    self.once(method, &params, limit, headers).await?
                }
                other => other?,
            };
            if self.hello.era == Era::Legacy {
                return Ok(answer);
            }
            match field::<String>(Some(&answer), "resultType").as_deref() {
                None | Some("complete") => return Ok(answer),
                Some("input_required") => {
                    let asked: BTreeMap<String, Value> = field(Some(&answer), "inputRequests").unwrap_or_default();
                    let state: Option<Value> = field(Some(&answer), "requestState");
                    let (true, Some(state)) = (asked.is_empty(), state) else {
                        return Err(Problem::Invalid("it asks for what we said that we cannot do".to_owned()));
                    };
                    params.insert("requestState".to_owned(), state);
                }
                Some(other) => {
                    let other: String = other.chars().take(40).collect();
                    return Err(Problem::Invalid(format!("an answer of the kind {other:?}")));
                }
            }
        }
        Err(Problem::Invalid(format!("it said {ROUNDS} times to ask again")))
    }

    fn in_a_session(&self) -> bool {
        self.hello.era == Era::Legacy && matches!(&self.link, Link::Http(http) if http.has_session())
    }

    /// Another session, with a server that has forgotten ours.
    async fn begin_again(&self) -> Result<(), Problem> {
        let Link::Http(http) = &self.link else { return Ok(()) };
        http.forget();
        let params = json!({"protocolVersion": self.hello.version, "capabilities": {}, "clientInfo": us()});
        let answer = self.once("initialize", &object(params), self.options.start, &[]).await?;
        http.agreed(&field::<String>(Some(&answer), "protocolVersion").unwrap_or_default());
        self.notify("notifications/initialized", None).await
    }

    async fn once(
        &self,
        method: &str,
        params: &Map<String, Value>,
        limit: Duration,
        headers: &[(String, String)],
    ) -> Result<Raw, Problem> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let era = self.hello.era;
        let mut params = params.clone();
        if era == Era::Modern {
            params.insert("_meta".to_owned(), meta().into());
        }
        let params = (!params.is_empty()).then(|| raw(&params));
        let message = Message::request(id, method, params);
        let answer = tokio::time::timeout(limit, self.exchange(&message, id, headers)).await;
        if answer.is_err() && matches!(self.link, Link::Http(_)) && era == Era::Legacy && method != "initialize" {
            // In the old age, to close the connection does not say anything.
            self.cancel(id).await;
        }
        let answer = answer.map_err(|_| Problem::TimedOut(limit))??;
        match (answer.error, answer.result) {
            (Some(failure), _) => Err(Problem::Refused(failure)),
            (None, Some(result)) => Ok(result),
            (None, None) => Err(Problem::Invalid("an answer with nothing in it".to_owned())),
        }
    }

    /// Sends a request and waits for its answer, for as long as it takes.
    async fn exchange(&self, message: &Message, id: u64, headers: &[(String, String)]) -> Result<Message, Problem> {
        match &self.link {
            Link::Stdio(stdio) => stdio.ask(message, id).await,
            Link::Http(http) => {
                let era = self.hello.era;
                let heard = |message: &Message| listen(&self.heard, era, message);
                let answer = http.send(&Sending { message, era, params: headers }, &heard).await?;
                answer.ok_or_else(|| Problem::Invalid("no answer".to_owned()))
            }
        }
    }

    /// Says that nobody wants the answer to this request any more. If that does not get there, there is nothing to do.
    async fn cancel(&self, id: u64) {
        let message = cancelled(id);
        match &self.link {
            Link::Stdio(stdio) => {
                if let Some(asked) = lock(&stdio.waiting).open.get_mut(&id) {
                    asked.cancelled = true;
                }
                let _ = stdio.input.send(message.line()).await;
            }
            Link::Http(http) => {
                let sending = Sending { message: &message, era: self.hello.era, params: &[] };
                let _ = tokio::time::timeout(Duration::from_secs(5), http.send(&sending, &|_| None)).await;
            }
        }
    }

    /// Everything of a list that comes in pages, as `tools` from `tools/list`.
    pub async fn list(&self, what: &str) -> Result<(Vec<Raw>, Vec<String>), Problem> {
        let method = format!("{what}/list");
        let mut all = Vec::new();
        let mut oddities = Vec::new();
        let mut seen = HashSet::new();
        let mut cursor: Option<String> = None;
        loop {
            let mut params = Map::new();
            if let Some(cursor) = &cursor {
                params.insert("cursor".to_owned(), cursor.as_str().into());
            }
            let page = self.request(&method, params, self.options.request).await?;
            let some: Option<Vec<Raw>> = field(Some(&page), what);
            all.extend(some.ok_or_else(|| Problem::Invalid(format!("{method} answers without `{what}`")))?);
            // Only when there is none is it the end. An empty one is as good as any.
            cursor = field(Some(&page), "nextCursor");
            let Some(next) = &cursor else { break };
            if !seen.insert(next.clone()) {
                oddities.push(format!("{method} gives the same page again and again"));
                break;
            }
            if seen.len() >= PAGES || all.len() >= THINGS {
                oddities.push(format!("{method} goes on after {} pages, and we stopped", seen.len()));
                break;
            }
        }
        Ok((all, oddities))
    }

    /// Its tools. Those that nobody can use over HTTP because their headers are wrong are not in the list.
    pub async fn tools(&self) -> Result<Tools, Problem> {
        if self.hello.capabilities.get("tools").is_none() {
            return Ok(Tools { oddities: vec!["it says that it has no tools".to_owned()], ..Tools::default() });
        }
        let (all, mut oddities) = self.list("tools").await?;
        let mut tools: Vec<Tool> = Vec::new();
        for one in all {
            let tool: Tool = match serde_json::from_str(one.get()) {
                Ok(tool) => tool,
                Err(_) => {
                    oddities.push("a tool that is none: it has no name, or something of it is no text".to_owned());
                    continue;
                }
            };
            if tools.iter().any(|other| other.name == tool.name) {
                oddities.push(format!("the tool {:?} is there twice", tool.name));
                continue;
            }
            if let (Link::Http(_), Era::Modern, Err(why)) = (&self.link, self.hello.era, tool.header_params()) {
                oddities.push(format!("nobody can use the tool {:?} over HTTP: {why}", tool.name));
                continue;
            }
            tools.push(tool);
        }
        Ok(Tools { tools, oddities })
    }

    /// Uses a tool, once.
    pub async fn call(&self, tool: &Tool, arguments: &Value, limit: Duration) -> Result<Outcome, Problem> {
        let headers = self.headers(tool, arguments)?;
        let params = json!({"name": tool.name, "arguments": arguments});
        let answer = self.request_with("tools/call", object(params), limit, &headers).await?;
        let bytes = answer.get().len() as u64;
        let mut all: Map<String, Value> = serde_json::from_str(answer.get())
            .map_err(|_| Problem::Invalid("a tool that answers something that is no object".to_owned()))?;
        let Some(Value::Array(content)) = all.remove("content") else {
            return Err(Problem::Invalid("a tool that answers without `content`".to_owned()));
        };
        let is_error = all.get("isError").and_then(Value::as_bool).unwrap_or(false);
        Ok(Outcome { content, structured: all.remove("structuredContent"), is_error, bytes })
    }

    /// Begins to use a tool, for whoever wants to cut it in the middle. Nothing is sent until somebody waits for it.
    pub fn begin(&self, tool: &Tool, arguments: &Value) -> Result<Ongoing<'_>, Problem> {
        let headers = self.headers(tool, arguments)?;
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut params = object(json!({"name": tool.name, "arguments": arguments}));
        if self.hello.era == Era::Modern {
            params.insert("_meta".to_owned(), meta().into());
        }
        let message = Message::request(id, "tools/call", Some(raw(&params)));
        let answer = Box::pin(async move { self.exchange(&message, id, &headers).await });
        Ok(Ongoing { client: self, id, answer: Some(answer) })
    }

    /// The parameters of a tool that go in headers too.
    fn headers(&self, tool: &Tool, arguments: &Value) -> Result<Vec<(String, String)>, Problem> {
        let mut headers = Vec::new();
        if matches!(self.link, Link::Http(_)) && self.hello.era == Era::Modern {
            for (path, name) in tool.header_params().map_err(Problem::Invalid)? {
                let value = path.iter().try_fold(arguments, |value, part| value.get(part));
                match value {
                    None | Some(Value::Null) => {}
                    Some(Value::String(text)) => headers.push((name, text.clone())),
                    Some(other) => headers.push((name, other.to_string())),
                }
            }
        }
        Ok(headers)
    }

    /// The number of its process, if it is a program that we have started and that has not ended.
    pub fn process(&self) -> Option<u32> {
        match &self.link {
            Link::Stdio(stdio) => stdio.process.number(),
            Link::Http(_) => None,
        }
    }

    /// What came without being asked for, or was not as it should, and how many times.
    pub fn heard(&self) -> BTreeMap<String, u64> {
        lock(&self.heard).clone()
    }

    /// How long each request has, if nobody says otherwise.
    pub fn limit(&self) -> Duration {
        self.options.request
    }

    /// Ends it as it should be ended. For a program, how it took that.
    pub async fn close(self) -> Option<Ending> {
        match self.link {
            Link::Stdio(stdio) => {
                let Stdio { process, input, .. } = *stdio;
                drop(input);
                Some(process.stop().await)
            }
            Link::Http(http) => {
                http.close().await;
                None
            }
        }
    }
}

/// An answer that somebody waits for.
type Coming<'a> = Pin<Box<dyn Future<Output = Result<Message, Problem>> + 'a>>;

/// A use of a tool that goes on. If this goes before the answer has come, the server hears that nobody wants it.
pub struct Ongoing<'a> {
    client: &'a Client,
    id: u64,
    /// Nothing once there is no more to hear.
    answer: Option<Coming<'a>>,
}

impl Ongoing<'_> {
    /// Waits for its end. Whoever stops waiting can wait again. When there is no more to hear, this never ends.
    pub async fn ended(&mut self) -> Result<Message, Problem> {
        let Some(answer) = &mut self.answer else { return std::future::pending().await };
        let ended = answer.await;
        self.answer = None;
        ended
    }

    /// Whether its answer can still come.
    pub fn can_answer(&self) -> bool {
        self.answer.is_some()
    }

    /// Cancels it, as its transport and its age do. Where that is to close the connection, no answer can come after it.
    /// Everywhere else we go on listening.
    pub async fn cancel(&mut self) {
        if matches!(self.client.link, Link::Http(_)) && self.client.hello.era == Era::Modern {
            self.answer = None;
        } else {
            self.client.cancel(self.id).await;
        }
    }
}

fn hello(era: Era, version: String, info: &Value, answer: &Raw) -> Hello {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    Hello {
        era,
        version,
        versions: Vec::new(),
        name: text(&info["name"]),
        server_version: text(&info["version"]),
        capabilities: field(Some(answer), "capabilities").unwrap_or_default(),
        instructions: field(Some(answer), "instructions"),
        ready_ms: 0.0,
    }
}

/// How many milliseconds ago this was.
pub fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}
