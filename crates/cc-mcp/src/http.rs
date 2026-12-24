//! Streamable HTTP, as a client, in both ages of the protocol.

use crate::client::Problem;
use crate::protocol::{Era, MODERN, header_value};
use crate::rpc::{Failure, Id, Kind, Message, code, raw};
use crate::sse::Events;
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::{Method, Response, StatusCode};
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// How many times we go on with an answer whose connection has ended before it.
const RESUMES: usize = 5;

/// An address that speaks MCP.
pub struct Http {
    client: reqwest::Client,
    url: reqwest::Url,
    headers: HeaderMap,
    largest: usize,
    /// What the server gave us to be known by, and the revision that we agreed on. Only in the old age.
    session: Mutex<Session>,
}

#[derive(Default, Clone)]
struct Session {
    id: Option<HeaderValue>,
    version: Option<String>,
}

/// One request on its way.
pub struct Sending<'a> {
    /// The message.
    pub message: &'a Message,
    /// The age that it belongs to.
    pub era: Era,
    /// More headers, from the parameters of a tool.
    pub params: &'a [(String, String)],
}

impl Http {
    /// An address, with the headers that somebody wrote for it.
    pub fn new(url: &str, headers: &BTreeMap<String, String>, largest: usize) -> Result<Self, Problem> {
        let url = reqwest::Url::parse(url).map_err(|_| Problem::Invalid("that is no address".to_owned()))?;
        let mut all = HeaderMap::new();
        for (name, value) in headers {
            let bad = || Problem::Invalid(format!("the header {name} cannot be sent"));
            let mut value = HeaderValue::from_str(value).map_err(|_| bad())?;
            value.set_sensitive(true);
            all.insert(HeaderName::from_bytes(name.as_bytes()).map_err(|_| bad())?, value);
        }
        let client = reqwest::Client::builder()
            // Another address would get the headers of this one.
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(20))
            .user_agent(concat!("cc-mcp/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|problem| Problem::Lost(problem.to_string()))?;
        Ok(Self { client, url, headers: all, largest, session: Mutex::default() })
    }

    /// The revision that both sides agreed on, for the headers of what comes after.
    pub fn agreed(&self, version: &str) {
        self.lock().version = Some(version.to_owned());
    }

    /// Whether the server has given us a session.
    pub fn has_session(&self) -> bool {
        self.lock().id.is_some()
    }

    /// Forgets the session, to begin again.
    pub fn forget(&self) {
        *self.lock() = Session::default();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn headers(&self, era: Era) -> HeaderMap {
        let mut headers = self.headers.clone();
        headers.insert("accept", HeaderValue::from_static("application/json, text/event-stream"));
        let session = self.lock().clone();
        let version = match era {
            Era::Modern => Some(MODERN.to_owned()),
            Era::Legacy => session.version,
        };
        if let Some(version) = version.and_then(|version| HeaderValue::from_str(&version).ok()) {
            headers.insert("mcp-protocol-version", version);
        }
        if let (Era::Legacy, Some(id)) = (era, session.id) {
            headers.insert("mcp-session-id", id);
        }
        headers
    }

    /// Sends a message and says what the server answers to it. A notification has no answer. `heard` gets everything
    /// else that comes on the way. If this is dropped, the connection is closed, which in the new age cancels.
    pub async fn send(
        &self,
        sending: &Sending<'_>,
        heard: &(dyn Fn(&Message) -> Option<Message> + Sync),
    ) -> Result<Option<Message>, Problem> {
        let mut headers = self.headers(sending.era);
        headers.insert("content-type", HeaderValue::from_static("application/json"));
        if sending.era == Era::Modern {
            let mut add = |name: &str, value: &str| {
                let name = HeaderName::from_bytes(name.as_bytes());
                let (Ok(name), Ok(value)) = (name, HeaderValue::from_str(&header_value(value))) else {
                    return Err(Problem::Invalid("a parameter that cannot be a header".to_owned()));
                };
                headers.insert(name, value);
                Ok(())
            };
            let method = sending.message.method.as_deref().unwrap_or_default();
            add("mcp-method", method)?;
            let field = match method {
                "tools/call" | "prompts/get" => Some("name"),
                "resources/read" => Some("uri"),
                _ => None,
            };
            let named: Option<String> =
                field.and_then(|field| crate::rpc::field(sending.message.params.as_ref(), field));
            if let Some(name) = named {
                add("mcp-name", &name)?;
            }
            for (name, value) in sending.params {
                add(&format!("mcp-param-{name}"), value)?;
            }
        }
        let body = serde_json::to_vec(sending.message).map_err(|problem| Problem::Invalid(problem.to_string()))?;
        let request = self.client.post(self.url.clone()).headers(headers).body(body);
        let response = request.send().await.map_err(|problem| lost(&problem))?;
        if sending.message.method.as_deref() == Some("initialize")
            && let Some(id) = response.headers().get("mcp-session-id")
        {
            self.lock().id = Some(id.clone());
        }
        let Some(id) = &sending.message.id else {
            return if response.status().is_success() { Ok(None) } else { Err(self.refused(response, None).await) };
        };
        if !response.status().is_success() {
            return Err(self.refused(response, Some(id)).await);
        }
        self.receive(response, id, sending.era, heard).await.map(Some)
    }

    /// Reads until the answer to this request.
    async fn receive(
        &self,
        response: Response,
        id: &Id,
        era: Era,
        heard: &(dyn Fn(&Message) -> Option<Message> + Sync),
    ) -> Result<Message, Problem> {
        let mine = |messages: Vec<Message>| {
            let mut found = None;
            let mut replies = Vec::new();
            for message in messages {
                match message.kind() {
                    Some(Kind::Answer(Some(other))) if other == *id => found = Some(message),
                    _ => replies.extend(heard(&message)),
                }
            }
            (found, replies)
        };
        if !is(&response, "text/event-stream") {
            let body = self.body(response).await?;
            let messages = Message::read(&body).map_err(|_| Problem::Invalid("an answer that is no message".into()))?;
            return mine(messages).0.ok_or_else(|| Problem::Invalid("the answer to another request".to_owned()));
        }
        let mut response = response;
        let (mut last, mut wait) = (None, Duration::from_secs(1));
        for _ in 0..=RESUMES {
            let mut events = Events::new(self.largest);
            let mut stream = response.bytes_stream();
            while let Some(Ok(bytes)) = stream.next().await {
                for event in events.add(&bytes).map_err(Problem::Invalid)? {
                    if event.id.is_some() {
                        last = event.id;
                    }
                    if let Some(retry) = event.retry {
                        wait = Duration::from_millis(retry.min(30_000));
                    }
                    // One without data only says from where to go on.
                    if event.data.is_empty() || event.kind != "message" {
                        continue;
                    }
                    let messages = Message::read(event.data.as_bytes())
                        .map_err(|_| Problem::Invalid("an event that is no message".to_owned()))?;
                    let (found, replies) = mine(messages);
                    for reply in replies {
                        self.reply(&reply, era).await;
                    }
                    if let Some(found) = found {
                        return Ok(found);
                    }
                }
            }
            // In the old age the rest can be asked for, if the server gave names to its events. In the new one, whatever
            // was on its way is lost.
            let (Era::Legacy, Some(last)) = (era, &last) else { break };
            tokio::time::sleep(wait).await;
            let mut headers = self.headers(era);
            headers.insert("accept", HeaderValue::from_static("text/event-stream"));
            headers.insert(
                "last-event-id",
                HeaderValue::from_str(last).map_err(|_| Problem::Invalid("a name of an event".to_owned()))?,
            );
            let request = self.client.get(self.url.clone()).headers(headers);
            response = request.send().await.map_err(|problem| lost(&problem))?;
            if !response.status().is_success() || !is(&response, "text/event-stream") {
                break;
            }
        }
        Err(Problem::Lost("the connection ended before the answer".to_owned()))
    }

    /// Answers something that the server has asked us. Only the old age has that. If it does not get there, the server
    /// has its own limit for it.
    async fn reply(&self, reply: &Message, era: Era) {
        if era == Era::Legacy
            && let Ok(body) = serde_json::to_vec(reply)
        {
            let request = self.client.post(self.url.clone()).headers(self.headers(era));
            let _ = request.header("content-type", "application/json").body(body).send().await;
        }
    }

    /// Why the server did not want it.
    async fn refused(&self, response: Response, id: Option<&Id>) -> Problem {
        let status = response.status();
        let body = if is(&response, "application/json") { self.body(response).await.ok() } else { None };
        // An error can come without the name of the request, if the server did not get to read it.
        let failure = body
            .and_then(|body| Message::read(&body).ok()?.pop())
            .filter(|message| message.id.is_none() || message.id.as_ref() == id);
        Problem::Http { status: status.as_u16(), failure: failure.and_then(|message| message.error) }
    }

    async fn body(&self, response: Response) -> Result<Vec<u8>, Problem> {
        let mut body = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(some) = stream.next().await {
            let some = some.map_err(|problem| lost(&problem))?;
            if body.len() + some.len() > self.largest {
                return Err(Problem::Invalid(format!("an answer of more than {} bytes", self.largest)));
            }
            body.extend_from_slice(&some);
        }
        Ok(body)
    }

    /// Whether it speaks the first version of HTTP for MCP, which had one address to listen and another to speak.
    pub async fn is_the_oldest(&self) -> bool {
        let ask = async {
            let request = self.client.get(self.url.clone()).headers(self.headers.clone());
            let response = request.header("accept", "text/event-stream").send().await.ok()?;
            let mut events = Events::new(64 * 1024);
            let mut stream = response.bytes_stream();
            while let Some(Ok(some)) = stream.next().await {
                if let Some(first) = events.add(&some).ok()?.first() {
                    return Some(first.kind == "endpoint");
                }
            }
            None
        };
        tokio::time::timeout(Duration::from_secs(10), ask).await.ok().flatten().unwrap_or(false)
    }

    /// Says goodbye, if there is a session to end.
    pub async fn close(&self) {
        if self.has_session() {
            let request = self.client.request(Method::DELETE, self.url.clone()).headers(self.headers(Era::Legacy));
            let _ = request.timeout(Duration::from_secs(5)).send().await;
            self.forget();
        }
    }
}

fn is(response: &Response, kind: &str) -> bool {
    let value = response.headers().get("content-type").and_then(|value| value.to_str().ok()).unwrap_or_default();
    value.split(';').next().unwrap_or_default().trim().eq_ignore_ascii_case(kind)
}

/// What went wrong with a connection, without its address, which can have a key in it.
fn lost(problem: &reqwest::Error) -> Problem {
    let mut cause: &dyn std::error::Error = problem;
    while let Some(deeper) = cause.source() {
        cause = deeper;
    }
    let why = if std::ptr::eq(cause, std::ptr::from_ref(problem).cast::<reqwest::Error>()) {
        "the connection failed".to_owned()
    } else {
        cause.to_string()
    };
    if problem.is_connect() { Problem::NotReached(why) } else { Problem::Lost(why) }
}

/// Whether a session is not known any more, so that nothing was done with the request.
pub fn session_is_gone(problem: &Problem) -> bool {
    matches!(problem, Problem::Http { status, .. } if *status == StatusCode::NOT_FOUND.as_u16())
}

/// What we answer to a server that asks us something: that we are here, and nothing else.
pub fn reply_to(message: &Message) -> Option<Message> {
    let Some(Kind::Request(id)) = message.kind() else { return None };
    Some(if message.method.as_deref() == Some("ping") {
        Message::answer(id, raw(&serde_json::json!({})))
    } else {
        Message::refusal(Some(id), Failure::new(code::METHOD_NOT_FOUND, "this client cannot do that"))
    })
}
