//! The other side: a server of MCP on standard input and output, for both ages at once.
//!
//! A request with a version in its `_meta` is served on its own, and `initialize` begins a conversation of the old age.
//! Each call runs apart, so one that is slow does not stop the others, and whoever cancels one ends it.

use crate::process::read_line;
use crate::protocol::{Era, LEGACY, META_SERVER, META_SUBSCRIPTION, META_VERSION, MODERN, modern_version};
use crate::rpc::{Failure, Id, Kind, Message, Raw, code, field, raw};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};
use tokio::task::AbortHandle;

/// How many calls can run at once. Whoever asks for more has to wait for one of them.
const AT_ONCE: usize = 256;

/// What a server can do. Everything else about the protocol is the same for all.
pub trait Service: Send + Sync + 'static {
    /// Its name and its version.
    fn info(&self) -> Value;
    /// What it tells the model about itself.
    fn instructions(&self) -> Option<String> {
        None
    }
    /// Its tools, for a client of this age.
    fn tools(&self, era: Era) -> Vec<Value>;
    /// How many tools go in one page.
    fn page(&self) -> usize {
        100
    }
    /// Whether it says when its tools change.
    fn changes(&self) -> bool {
        false
    }
    /// The answer to a request that is not about tools. Nothing if it does not know it.
    fn other(&self, _method: &str, _params: &Map<String, Value>, _era: Era) -> Option<Value> {
        None
    }
    /// Somebody has cancelled a call that goes on. Whether it stops.
    fn stops(&self) -> bool {
        true
    }
    /// Whether it reads nothing else while a tool works.
    fn one_at_a_time(&self) -> bool {
        false
    }
    /// Uses a tool. The answer is a `CallToolResult`.
    fn call(&self, call: Call) -> impl Future<Output = Result<Value, Failure>> + Send;
}

/// One use of a tool.
pub struct Call {
    /// Which tool.
    pub name: String,
    /// With what.
    pub arguments: Value,
    /// All that came with it.
    pub params: Map<String, Value>,
    /// The age of whoever calls.
    pub era: Era,
    /// To say something meanwhile.
    pub peer: Peer,
}

/// Whoever is on the other side of a connection.
#[derive(Clone)]
pub struct Peer {
    out: mpsc::Sender<Message>,
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    running: HashMap<Id, AbortHandle>,
    /// What we have asked the client, and who waits for its answer.
    asked: HashMap<u64, oneshot::Sender<Message>>,
    next: u64,
    /// The `subscriptions/listen` that want to know when the tools change.
    listening: Vec<Id>,
    /// A conversation of the old age has begun.
    initialized: bool,
}

fn lock(state: &Mutex<State>) -> std::sync::MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Peer {
    /// One that hears what we say through this channel.
    pub fn new(out: mpsc::Sender<Message>) -> Self {
        Self { out, state: Arc::default() }
    }

    /// The same one, heard through another channel. Over HTTP each request has its own.
    pub fn through(&self, out: mpsc::Sender<Message>) -> Self {
        Self { out, state: self.state.clone() }
    }

    /// Sends a message as it is.
    pub async fn send(&self, message: Message) {
        // If nobody listens any more, the end is near and somebody else sees to it.
        let _ = self.out.send(message).await;
    }

    /// Tells something.
    pub async fn notify(&self, method: &str, params: Value) {
        self.send(Message::notification(method, Some(raw(&params)))).await;
    }

    /// Asks the client for something. Only clients of the old age can be asked.
    pub async fn ask(&self, method: &str, params: Value) -> Result<Raw, Failure> {
        let (tell, answer) = oneshot::channel();
        let id = {
            let mut state = lock(&self.state);
            state.next += 1;
            let id = state.next;
            state.asked.insert(id, tell);
            id
        };
        self.send(Message::request(id, method, Some(raw(&params)))).await;
        let lost = || Failure::new(code::INTERNAL, "the client has gone");
        let answer = answer.await.map_err(|_| lost())?;
        answer.error.map_or_else(|| answer.result.ok_or_else(lost), Err)
    }

    /// Says to everybody who wants to know that the tools are others.
    pub async fn tools_changed(&self) {
        let (old, listening) = {
            let state = lock(&self.state);
            (state.initialized, state.listening.clone())
        };
        let method = "notifications/tools/list_changed";
        if old {
            self.send(Message::notification(method, None)).await;
        }
        for id in listening {
            self.notify(method, json!({"_meta": {META_SUBSCRIPTION: id}})).await;
        }
    }

    /// Whether a call goes on.
    pub fn is_busy(&self) -> bool {
        !lock(&self.state).running.is_empty()
    }

    /// Stops all that runs.
    pub fn stop(&self) {
        let mut state = lock(&self.state);
        state.running.drain().for_each(|(_, one)| one.abort());
        state.asked.clear();
    }
}

/// Which ages a server speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Eras {
    /// Only `2026-07-28`.
    Modern,
    /// Only those with `initialize`.
    Legacy,
    /// Both.
    Both,
}

impl Eras {
    fn has(self, era: Era) -> bool {
        match self {
            Self::Both => true,
            Self::Modern => era == Era::Modern,
            Self::Legacy => era == Era::Legacy,
        }
    }

    fn versions(self) -> Vec<&'static str> {
        let modern = self.has(Era::Modern).then_some(MODERN);
        modern.into_iter().chain(LEGACY.into_iter().filter(|_| self.has(Era::Legacy))).collect()
    }
}

/// Serves until the input ends.
pub async fn serve(
    service: Arc<impl Service>,
    eras: Eras,
    mut input: impl AsyncBufRead + Unpin,
    mut output: impl AsyncWrite + Unpin + Send + 'static,
) -> std::io::Result<()> {
    let (out, mut messages) = mpsc::channel::<Message>(1024);
    let writer = tokio::spawn(async move {
        while let Some(message) = messages.recv().await {
            output.write_all(&message.line()).await?;
            output.flush().await?;
        }
        std::io::Result::Ok(())
    });
    let peer = Peer::new(out);
    while let Some(line) = read_line(&mut input, crate::process::LARGEST).await? {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        match Message::read(&line) {
            Ok(messages) => {
                for message in messages {
                    receive(&service, eras, &peer, message).await;
                }
            }
            Err(_) => peer.send(Message::refusal(None, Failure::new(code::PARSE, "that is no message"))).await,
        }
        if writer.is_finished() {
            break;
        }
    }
    peer.stop();
    drop(peer);
    // What was already answered still goes out, if somebody reads it.
    match tokio::time::timeout(Duration::from_secs(2), writer).await {
        Ok(Ok(Err(problem))) if problem.kind() != std::io::ErrorKind::BrokenPipe => Err(problem),
        _ => Ok(()),
    }
}

/// Takes one message. What has an answer gets it through the peer, sooner or later.
pub async fn receive<S: Service>(service: &Arc<S>, eras: Eras, peer: &Peer, message: Message) {
    let id = match message.kind() {
        Some(Kind::Request(id)) => id,
        Some(Kind::Answer(id)) => {
            let whose = id.and_then(|id| lock(&peer.state).asked.remove(&id.number()?));
            if let Some(whose) = whose {
                let _ = whose.send(message);
            }
            return;
        }
        Some(Kind::Notification) => {
            if message.method.as_deref() == Some("notifications/cancelled")
                && let Some(id) = field::<Id>(message.params.as_ref(), "requestId")
            {
                let mut state = lock(&peer.state);
                state.listening.retain(|one| *one != id);
                if state.running.contains_key(&id)
                    && service.stops()
                    && let Some(running) = state.running.remove(&id)
                {
                    running.abort();
                }
            }
            return;
        }
        None => {
            let failure = Failure::new(code::INVALID_REQUEST, "that is neither a request nor an answer");
            peer.send(Message::refusal(message.id, failure)).await;
            return;
        }
    };
    match first(service, eras, peer, &id, &message) {
        First::Answer(answer) => peer.send(answer).await,
        First::Listen(accepted) => {
            let params = json!({"_meta": {META_SUBSCRIPTION: id}, "notifications": accepted});
            peer.notify("notifications/subscriptions/acknowledged", params).await;
        }
        First::Call(call) => {
            if lock(&peer.state).running.len() >= AT_ONCE {
                let failure = Failure::new(code::BUSY, "too many calls at once");
                peer.send(Message::refusal(Some(id), failure)).await;
                return;
            }
            let alone = service.one_at_a_time();
            let (service, own) = (service.clone(), peer.clone());
            let era = call.era;
            // It waits until it is written down, so that it cannot end before that.
            let (go, wait) = oneshot::channel::<()>();
            let name = id.clone();
            let task = tokio::spawn(async move {
                let _ = wait.await;
                let answer = match service.call(*call).await {
                    Ok(result) => Message::answer(name.clone(), raw(&finished(&*service, era, result))),
                    Err(failure) => Message::refusal(Some(name.clone()), failure),
                };
                lock(&own.state).running.remove(&name);
                own.send(answer).await;
            });
            lock(&peer.state).running.insert(id, task.abort_handle());
            let _ = go.send(());
            if alone {
                let _ = task.await;
            }
        }
    }
}

/// What to do with a request.
enum First {
    Answer(Message),
    Listen(Value),
    Call(Box<Call>),
}

fn first<S: Service>(service: &Arc<S>, eras: Eras, peer: &Peer, id: &Id, message: &Message) -> First {
    match decide(&**service, eras, peer, id, message) {
        Ok(first) => first,
        Err(failure) => First::Answer(Message::refusal(Some(id.clone()), failure)),
    }
}

fn decide(service: &impl Service, eras: Eras, peer: &Peer, id: &Id, message: &Message) -> Result<First, Failure> {
    let method = message.method.as_deref().unwrap_or_default();
    let params: Map<String, Value> =
        message.params.as_ref().and_then(|params| serde_json::from_str(params.get()).ok()).unwrap_or_default();
    let answer =
        |era, value: Value| Ok(First::Answer(Message::answer(id.clone(), raw(&finished(service, era, value)))));
    let unknown = || Err(Failure::new(code::METHOD_NOT_FOUND, format!("there is no {method:.80}")));
    let version = modern_version(message.params.as_ref());
    let era = if version.is_some() || method == "server/discover" { Era::Modern } else { Era::Legacy };
    if !eras.has(era) {
        return match era {
            Era::Modern => unknown(),
            Era::Legacy => Err(Failure::new(
                if method == "initialize" { code::UNSUPPORTED_VERSION } else { code::INVALID_PARAMS },
                format!("every request needs {META_VERSION} in its _meta"),
            )
            .with(json!({"supported": eras.versions(), "requested": params.get("protocolVersion")}))),
        };
    }
    if era == Era::Modern {
        let Some(version) = version else {
            return Err(Failure::new(code::INVALID_PARAMS, format!("there is no {META_VERSION} in its _meta")));
        };
        if version != MODERN {
            return Err(Failure::new(code::UNSUPPORTED_VERSION, "Unsupported protocol version")
                .with(json!({"supported": eras.versions(), "requested": version})));
        }
    }
    let capabilities = json!({"tools": {"listChanged": service.changes()}});
    match (method, era) {
        ("server/discover", _) => {
            let mut hello = json!({
                "supportedVersions": eras.versions(),
                "capabilities": capabilities,
                "ttlMs": 0,
                "cacheScope": "private",
            });
            if let Some(instructions) = service.instructions() {
                hello["instructions"] = instructions.into();
            }
            answer(era, hello)
        }
        ("initialize", Era::Legacy) => {
            lock(&peer.state).initialized = true;
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or_default();
            let version = LEGACY.into_iter().find(|version| *version == asked).unwrap_or(LEGACY[0]);
            let mut hello =
                json!({"protocolVersion": version, "capabilities": capabilities, "serverInfo": service.info()});
            if let Some(instructions) = service.instructions() {
                hello["instructions"] = instructions.into();
            }
            answer(era, hello)
        }
        ("ping", Era::Legacy) => answer(era, json!({})),
        ("tools/list", _) => {
            let tools = service.tools(era);
            let from = match params.get("cursor") {
                None | Some(Value::Null) => 0,
                Some(cursor) => cursor
                    .as_str()
                    .and_then(|cursor| cursor.parse().ok())
                    .filter(|from| *from <= tools.len())
                    .ok_or_else(|| Failure::new(code::INVALID_PARAMS, "that is no cursor of ours"))?,
            };
            let next = from + service.page().max(1);
            let mut page = json!({"tools": tools.iter().skip(from).take(service.page().max(1)).collect::<Vec<_>>()});
            if next < tools.len() {
                page["nextCursor"] = next.to_string().into();
            }
            if era == Era::Modern {
                page["ttlMs"] = 0.into();
                page["cacheScope"] = "private".into();
            }
            answer(era, page)
        }
        ("subscriptions/listen", Era::Modern) => {
            let wanted = service.changes()
                && params.get("notifications").is_some_and(|wanted| wanted["toolsListChanged"] == true);
            if wanted {
                lock(&peer.state).listening.push(id.clone());
            }
            Ok(First::Listen(if wanted { json!({"toolsListChanged": true}) } else { json!({}) }))
        }
        ("tools/call", _) => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
            if !service.tools(era).iter().any(|tool| tool["name"] == *name) {
                return Err(Failure::new(code::INVALID_PARAMS, format!("there is no tool called {name:.80}")));
            }
            let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            Ok(First::Call(Box::new(Call { name, arguments, params, era, peer: peer.clone() })))
        }
        _ => match service.other(method, &params, era) {
            Some(value) => answer(era, value),
            None => unknown(),
        },
    }
}

/// What every answer of the new age has.
fn finished(service: &impl Service, era: Era, mut result: Value) -> Value {
    if era == Era::Modern && result.is_object() {
        if result.get("resultType").is_none() {
            result["resultType"] = "complete".into();
        }
        result["_meta"][META_SERVER] = service.info();
    }
    result
}

/// The answer of a tool with this to read, and the same for programs.
pub fn structured(value: &Value) -> Value {
    json!({"content": [{"type": "text", "text": value.to_string()}], "structuredContent": value})
}

/// The answer of a tool that failed.
pub fn failed(why: &str) -> Value {
    json!({"content": [{"type": "text", "text": why}], "isError": true})
}
