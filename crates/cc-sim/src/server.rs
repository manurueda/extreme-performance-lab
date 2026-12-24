//! The server: what it hears, what it says and what it writes down.

use crate::key;
use crate::plan::{End, Plan, Step, event, problem};

use crate::request::Asked;
use crate::scenario::{Fail, Scenario};
use crate::script::{Decision, Move, Report, Script};
use anyhow::Context as _;
use bytes::Bytes;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Full, Limited, StreamBody};
use hyper::body::{Frame, Incoming};
use hyper::header::{CONTENT_ENCODING, CONTENT_TYPE, HeaderName, HeaderValue};
use hyper::{HeaderMap, Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use lab_core::event::{Body, Event, RequestFailed, RequestFinished, Source, Usage};
use lab_core::{Clock, RunId, Stamp, SystemClock, jsonl};
use serde_json::{Value, json};
use std::io::{self, Read as _};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{Instant, sleep, sleep_until};

/// The largest request that we take, before and after taking it out of gzip.
const LARGEST: usize = 64 << 20;
/// How many connections there may be at once.
const CONNECTIONS: usize = 4096;
/// If nothing leaves for this long, a `ping` does.
const PING: Duration = Duration::from_secs(10);
/// What we say that there is, if somebody asks for the models.
const MODELS: [&str; 4] = ["claude-fable-5-2", "claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5"];

type Out = UnsyncBoxBody<Bytes, io::Error>;

/// Where to listen and what to write down.
#[derive(Debug, Clone)]
pub struct Options {
    /// Where to listen. Only an address of this computer, and with port 0 any that is free.
    pub listen: SocketAddr,
    /// Where to write what happens, as events.
    pub events: Option<PathBuf>,
    /// Of which run those events are.
    pub run_id: Option<RunId>,
    /// A folder for the whole requests, without any key. They have what was asked in them, so it is only for looking at
    /// what Claude Code sends.
    pub keep_requests: Option<PathBuf>,
    /// Whether to say on standard error what nobody expected.
    pub quiet: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { listen: ([127, 0, 0, 1], 0).into(), events: None, run_id: None, keep_requests: None, quiet: false }
    }
}

/// A provider that is listening. When this goes, so does it.
#[derive(Debug)]
pub struct Server {
    address: SocketAddr,
    shared: Arc<Shared>,
    stop: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
}

/// What all the connections have in common.
#[derive(Debug)]
struct Shared {
    script: Mutex<Script>,
    events: Option<Mutex<jsonl::Writer>>,
    run_id: Option<RunId>,
    keep: Option<PathBuf>,
    kept: std::sync::atomic::AtomicU64,
    quiet: bool,
}

impl Server {
    /// Begins to listen.
    pub async fn start(scenario: Scenario, options: Options) -> anyhow::Result<Self> {
        anyhow::ensure!(options.listen.ip().is_loopback(), "{} is not an address of this computer", options.listen);
        let events = options.events.map(jsonl::Writer::open).transpose()?.map(Mutex::new);
        if let Some(folder) = &options.keep_requests {
            std::fs::create_dir_all(folder).with_context(|| folder.display().to_string())?;
        }
        let listener = TcpListener::bind(options.listen).await.with_context(|| options.listen.to_string())?;
        let address = listener.local_addr()?;
        let shared = Arc::new(Shared {
            script: Mutex::new(Script::new(scenario)),
            events,
            run_id: options.run_id,
            keep: options.keep_requests,
            kept: Default::default(),
            quiet: options.quiet,
        });
        let (stop, stopped) = oneshot::channel();
        let task = tokio::spawn(accept(listener, shared.clone(), stopped));
        Ok(Self { address, shared, stop: Some(stop), task })
    }

    /// Where it listens.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// What `ANTHROPIC_BASE_URL` has to say.
    pub fn url(&self) -> String {
        format!("http://{}", self.address)
    }

    /// What has happened until now.
    pub fn report(&self) -> Report {
        lock(&self.shared.script).report()
    }

    /// Stops, with whatever is going on, and says what happened.
    pub async fn stop(mut self) -> Report {
        drop(self.stop.take());
        let _ = (&mut self.task).await;
        self.report()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Who panics while holding one of ours leaves nothing half done in it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

async fn accept(listener: TcpListener, shared: Arc<Shared>, mut stopped: oneshot::Receiver<()>) {
    // When this ends, the set goes, and with it every connection.
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            _ = &mut stopped => return,
            Some(_) = connections.join_next() => {}
            accepted = listener.accept(), if connections.len() < CONNECTIONS => match accepted {
                Ok((socket, _)) => {
                    connections.spawn(serve(socket, shared.clone()));
                }
                // No more files, for example. It passes when a connection ends.
                Err(problem) => {
                    shared.say(&format!("nobody could connect: {problem}"));
                    sleep(Duration::from_millis(50)).await;
                }
            }
        }
    }
}

async fn serve(socket: TcpStream, shared: Arc<Shared>) {
    // A piece leaves when it is its time, and not when there are more.
    let _ = socket.set_nodelay(true);
    let service = hyper::service::service_fn(move |request| {
        let shared = shared.clone();
        async move { shared.answer(request).await }
    });
    // It ends with an error when we cut it, or when they do. Either way it is in the events.
    let _ = hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(socket), service).await;
}

impl Shared {
    fn say(&self, text: &str) {
        if !self.quiet {
            eprintln!("cc-sim: {text}");
        }
    }

    fn write(&self, event: &Event) {
        if let Some(events) = &self.events
            && let Err(problem) = lock(events).write(event)
        {
            self.say(&format!("an event is lost: {problem}"));
        }
    }

    fn note(&self, text: String) {
        let mut event = Event::new(SystemClock.now(), Source::Sim, Body::Note { text });
        event.run_id = self.run_id.clone();
        self.write(&event);
    }

    /// An error here ends the connection without an answer.
    async fn answer(self: Arc<Self>, request: Request<Incoming>) -> Result<Response<Out>, io::Error> {
        let started = Moment::now();
        let (head, body) = request.into_parts();
        if has_real_key(&head.headers) {
            lock(&self.script).real_key();
            self.say(key::REFUSAL.trim_start_matches("cc-sim: "));
            self.note("somebody came with a key that looks real, and was refused".into());
            return Ok(refuse(StatusCode::UNAUTHORIZED, "authentication_error", key::REFUSAL));
        }
        let path = head.uri.path().to_owned();
        let known = match (&head.method, path.as_str()) {
            (&Method::POST, "/v1/messages" | "/v1/messages/count_tokens") => true,
            (&Method::HEAD | &Method::GET, "/api/hello") => {
                return Ok(answer(StatusCode::OK, &json!({ "message": "hello" })));
            }
            (&Method::GET, "/v1/models") => {
                let all: Vec<_> = MODELS.iter().map(|id| model(id)).collect();
                let whole = json!({ "data": all, "has_more": false, "first_id": MODELS[0], "last_id": MODELS[3] });
                return Ok(answer(StatusCode::OK, &whole));
            }
            (&Method::GET, _) => match path.strip_prefix("/v1/models/").filter(|id| id.starts_with("claude-")) {
                Some(id) => return Ok(answer(StatusCode::OK, &model(id))),
                None => false,
            },
            _ => false,
        };
        let body = match read(&head.headers, body).await {
            Ok(body) => body,
            Err((status, what)) => return Ok(refuse(status, "invalid_request_error", &what)),
        };
        self.keep(&head.method, &path, &head.headers, &body);
        if !known {
            let what = format!("asked for {} {path}, and there is nothing there", head.method);
            self.say(&what);
            self.note(what);
            return Ok(refuse(StatusCode::NOT_FOUND, "not_found_error", "cc-sim has nothing there"));
        }
        let asked = match Asked::read(&head.headers, &body) {
            Ok(asked) => asked,
            Err(what) => {
                self.note(format!("a request that is none: {what}"));
                return Ok(refuse(StatusCode::BAD_REQUEST, "invalid_request_error", &what));
            }
        };
        if path.ends_with("/count_tokens") {
            return Ok(answer(StatusCode::OK, &json!({ "input_tokens": asked.tokens })));
        }
        let decision = lock(&self.script).decide(&asked, std::time::Instant::now());
        if let Some(what) = &decision.unexpected {
            self.say(&format!("no rule expects this: {what}"));
            self.note(format!("no rule expects this: {what}"));
        }
        self.play(asked, decision, started).await
    }

    /// Does what was decided.
    async fn play(
        self: Arc<Self>,
        asked: Asked,
        decision: Decision,
        started: Moment,
    ) -> Result<Response<Out>, io::Error> {
        let mut log = Log::new(self, &asked, &decision.request, started);
        log.write(started.stamp, Body::RequestStarted { model: Some(asked.model.clone()) });
        let mut response = match decision.what {
            Move::Fail(Fail::Refuse | Fail::Cut { .. } | Fail::Error { .. }) => {
                log.failed(None, "refused", None);
                return Err(io::Error::other("cut, as the scenario says"));
            }
            Move::Fail(Fail::Http { status, retry_after_s, should_retry, message }) => {
                let kind = kind_of(status);
                log.failed(Some(status), kind, retry_after_s.map(|seconds| seconds as f64 * 1000.0));
                let message = message.unwrap_or_else(|| "cc-sim was told to fail here".into());
                let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
                let mut response = answer(status, &problem(kind, &message, Some(&decision.request)));
                if let Some(seconds) = retry_after_s {
                    response.headers_mut().insert("retry-after", HeaderValue::from(seconds));
                }
                if let Some(should) = should_retry {
                    let should = HeaderValue::from_static(if should { "true" } else { "false" });
                    response.headers_mut().insert("x-should-retry", should);
                }
                response
            }
            Move::Limited { limit, wait, used } => {
                let now = SystemClock.now();
                let resets_at = now.plus(wait).utc.as_second();
                log.write(
                    now,
                    Body::RateLimit {
                        limit: Some(limit.clone()),
                        status: Some("rejected".into()),
                        used: Some(used),
                        resets_at: Some(resets_at),
                    },
                );
                log.failed(Some(429), "rate_limit_error", Some(wait.as_secs_f64() * 1000.0));
                let message = format!("the limit {limit:?} of this scenario is full");
                let whole = problem("rate_limit_error", &message, Some(&decision.request));
                let mut response = answer(StatusCode::TOO_MANY_REQUESTS, &whole);
                let seconds = wait.as_millis().div_ceil(1000).max(1);
                response
                    .headers_mut()
                    .insert("retry-after", HeaderValue::from(u64::try_from(seconds).unwrap_or(u64::MAX)));
                response
            }
            Move::Say(plan) if asked.stream => {
                sleep_until(started.instant + plan.first).await;
                let stream = futures_util::stream::unfold(Playing::new(*plan, log, started.instant), Playing::next);
                let mut response = Response::new(StreamBody::new(stream).boxed_unsync());
                let kind = HeaderValue::from_static("text/event-stream; charset=utf-8");
                response.headers_mut().insert(CONTENT_TYPE, kind);
                response.headers_mut().insert("cache-control", HeaderValue::from_static("no-cache"));
                response
            }
            Move::Say(plan) => {
                sleep_until(started.instant + plan.last).await;
                match &plan.end {
                    End::Whole => {
                        log.write(SystemClock.now(), Body::RequestFirstEvent);
                        log.finished(&plan);
                        answer(StatusCode::OK, &plan.message)
                    }
                    End::Cut => {
                        log.failed(None, "cut", None);
                        return Err(io::Error::other("cut, as the scenario says"));
                    }
                    End::Error(kind) => {
                        let status = status_of(kind);
                        log.failed(Some(status.as_u16()), kind, None);
                        answer(status, &problem(kind, "cc-sim was told to fail here", Some(&decision.request)))
                    }
                }
            }
        };
        let headers = response.headers_mut();
        for (name, value) in &decision.headers {
            // `Scenario::check` has seen that they are good.
            if let (Ok(name), Ok(value)) = (HeaderName::try_from(name), HeaderValue::try_from(value)) {
                headers.insert(name, value);
            }
        }
        if let Ok(request) = HeaderValue::try_from(&decision.request) {
            headers.insert("request-id", request);
        }
        Ok(response)
    }

    /// Keeps a request whole, if somebody wants to look at it.
    fn keep(&self, method: &Method, path: &str, headers: &HeaderMap, body: &[u8]) {
        let Some(folder) = &self.keep else { return };
        let number = self.kept.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let headers: serde_json::Map<String, Value> = headers
            .iter()
            .filter(|(name, _)| {
                !lab_core::private::names_a_secret(name.as_str()) || name.as_str().contains("session-id")
            })
            .map(|(name, value)| (name.to_string(), String::from_utf8_lossy(value.as_bytes()).into()))
            .collect();
        let body = serde_json::from_slice(body).unwrap_or_else(|_| Value::from(format!("{} bytes", body.len())));
        let whole = json!({ "method": method.as_str(), "path": path, "headers": headers, "body": body });
        if let Err(problem) = keep_one(folder, number, &whole) {
            self.say(&format!("a request was not kept: {problem}"));
        }
    }
}

fn keep_one(folder: &Path, number: u64, whole: &Value) -> Result<(), lab_core::Error> {
    jsonl::replace(&folder.join(format!("{number:05}.json")), format!("{whole:#}\n").as_bytes())
}

/// The same moment, for writing it down and for waiting.
#[derive(Debug, Clone, Copy)]
struct Moment {
    stamp: Stamp,
    instant: Instant,
}

impl Moment {
    fn now() -> Self {
        Self { stamp: SystemClock.now(), instant: Instant::now() }
    }
}

/// What is written down about one request. It always has an end: if nobody says one, whoever asked has gone.
#[derive(Debug)]
struct Log {
    shared: Arc<Shared>,
    names: Event,
    started: Stamp,
    first: Option<Stamp>,
    ended: bool,
}

impl Log {
    fn new(shared: Arc<Shared>, asked: &Asked, request: &str, started: Moment) -> Self {
        let mut names = Event::new(started.stamp, Source::Sim, Body::RequestFirstEvent);
        names.run_id = shared.run_id.clone();
        names.session_id = asked.session.clone().map(Into::into);
        names.agent_id = asked.agent.clone().map(Into::into);
        names.parent_id = asked.parent.clone().map(Into::into);
        names.request_id = Some(request.into());
        Self { shared, names, started: started.stamp, first: None, ended: false }
    }

    fn write(&mut self, at: Stamp, body: Body) {
        if body == Body::RequestFirstEvent {
            self.first = Some(at);
        }
        self.shared.write(&Event { at, body, ..self.names.clone() });
    }

    fn failed(&mut self, status: Option<u16>, error: &str, retry_in_ms: Option<f64>) {
        self.ended = true;
        let failed = RequestFailed { status, error: Some(error.into()), retry_in_ms, ..Default::default() };
        self.write(SystemClock.now(), Body::RequestFailed(failed));
    }

    fn finished(&mut self, plan: &Plan) {
        self.finished_with(plan.message["model"].as_str(), plan.usage, &plan.stop_reason);
    }

    fn finished_with(&mut self, model: Option<&str>, usage: Usage, stop_reason: &str) {
        self.ended = true;
        let now = SystemClock.now();
        let ms = |later: Stamp| later.since(self.started).as_secs_f64() * 1000.0;
        let finished = RequestFinished {
            model: model.map(str::to_owned),
            usage,
            stop_reason: Some(stop_reason.to_owned()),
            duration_ms: Some(ms(now)),
            ttft_ms: self.first.map(ms),
            ..Default::default()
        };
        self.write(now, Body::RequestFinished(finished));
    }
}

impl Drop for Log {
    fn drop(&mut self) {
        if !self.ended {
            self.failed(None, "whoever asked went away", None);
        }
    }
}

/// A stream that is leaving.
struct Playing {
    steps: std::vec::IntoIter<Step>,
    next: Option<Step>,
    plan: Plan,
    log: Log,
    start: Instant,
    over: bool,
}

impl Playing {
    fn new(mut plan: Plan, log: Log, start: Instant) -> Self {
        let mut steps = std::mem::take(&mut plan.steps).into_iter();
        Self { next: steps.next(), steps, plan, log, start, over: false }
    }

    async fn next(mut self) -> Option<(Result<Frame<Bytes>, io::Error>, Self)> {
        if self.over {
            return None;
        }
        let Some(step) = self.next.take() else {
            // Only what is cut gets here: the others say that they are over with their last step.
            self.over = true;
            self.log.failed(None, "cut", None);
            return Some((Err(io::Error::other("cut, as the scenario says")), self));
        };
        let moment = self.start + step.at;
        if moment.duration_since(Instant::now()) > PING {
            sleep(PING).await;
            self.next = Some(step);
            return Some((Ok(Frame::data(event("ping", &json!({ "type": "ping" })))), self));
        }
        sleep_until(moment).await;
        self.next = self.steps.next();
        // Written before it leaves: whoever gets the last piece may look at the events at once.
        if self.log.first.is_none() {
            self.log.write(SystemClock.now(), Body::RequestFirstEvent);
        }
        if let Some((of, bytes)) = step.piece {
            self.log.write(SystemClock.now(), Body::StreamChunk { of, bytes });
        }
        if self.next.is_none() {
            match &self.plan.end {
                End::Whole => {
                    self.over = true;
                    self.log.finished(&self.plan);
                }
                End::Error(kind) => {
                    self.over = true;
                    self.log.failed(None, kind, None);
                }
                End::Cut => {}
            }
        }
        Some((Ok(Frame::data(step.bytes)), self))
    }
}

/// Reads the whole request, out of gzip if it was in it.
async fn read(headers: &HeaderMap, body: Incoming) -> Result<Bytes, (StatusCode, String)> {
    let large = || (StatusCode::PAYLOAD_TOO_LARGE, format!("a request has at most {LARGEST} bytes"));
    let body = match Limited::new(body, LARGEST).collect().await {
        Ok(body) => body.to_bytes(),
        Err(problem) if problem.is::<http_body_util::LengthLimitError>() => return Err(large()),
        Err(problem) => return Err((StatusCode::BAD_REQUEST, problem.to_string())),
    };
    match headers.get(CONTENT_ENCODING).map(HeaderValue::as_bytes) {
        None | Some(b"identity") => Ok(body),
        Some(b"gzip") => {
            let mut whole = Vec::new();
            let mut reader = flate2::read::MultiGzDecoder::new(&body[..]).take(LARGEST as u64 + 1);
            match reader.read_to_end(&mut whole) {
                Ok(_) if whole.len() > LARGEST => Err(large()),
                Ok(_) => Ok(whole.into()),
                Err(problem) => Err((StatusCode::BAD_REQUEST, format!("this is not gzip: {problem}"))),
            }
        }
        Some(_) => Err((StatusCode::UNSUPPORTED_MEDIA_TYPE, "only gzip is understood".into())),
    }
}

/// Whether one of the headers where a key goes has one that looks real.
fn has_real_key(headers: &HeaderMap) -> bool {
    let keys = headers.get_all("x-api-key").iter();
    keys.chain(headers.get_all("authorization")).any(|value| {
        // What is not text is not a dummy of ours.
        value.to_str().map_or(true, |text| key::looks_real(text.trim().trim_start_matches("Bearer ")))
    })
}

fn answer(status: StatusCode, whole: &Value) -> Response<Out> {
    let body = Full::new(Bytes::from(whole.to_string())).map_err(|never| match never {}).boxed_unsync();
    let mut response = Response::new(body);
    *response.status_mut() = status;
    response.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    response
}

/// An error that is not in the scenario. Nobody has to try it again.
fn refuse(status: StatusCode, kind: &str, message: &str) -> Response<Out> {
    let mut response = answer(status, &problem(kind, message, None));
    response.headers_mut().insert("x-should-retry", HeaderValue::from_static("false"));
    response
}

fn model(id: &str) -> Value {
    json!({ "type": "model", "id": id, "display_name": id, "created_at": "2026-12-24T00:00:00Z" })
}

/// What the API calls an error with this status.
fn kind_of(status: u16) -> &'static str {
    match status {
        400 | 422 => "invalid_request_error",
        401 => "authentication_error",
        402 => "billing_error",
        403 => "permission_error",
        404 => "not_found_error",
        413 => "request_too_large",
        429 => "rate_limit_error",
        504 => "timeout_error",
        529 => "overloaded_error",
        _ => "api_error",
    }
}

/// And the other way around.
fn status_of(kind: &str) -> StatusCode {
    let status = (400..600).find(|status| kind_of(*status) == kind).unwrap_or(500);
    StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_has_its_status() {
        for status in [400, 401, 402, 403, 404, 413, 429, 504, 529] {
            assert_eq!(status_of(kind_of(status)).as_u16(), status);
        }
        assert_eq!(status_of("something new").as_u16(), 500);
    }

    #[test]
    fn a_key_is_looked_for_in_both_headers() {
        let with = |name: &'static str, value: String| {
            let mut headers = HeaderMap::new();
            headers.insert(name, HeaderValue::try_from(value).unwrap());
            has_real_key(&headers)
        };
        let real = format!("sk-ant-oat01-{}", "x".repeat(80));
        assert!(with("x-api-key", real.clone()) && with("authorization", format!("Bearer {real}")));
        assert!(!with("x-api-key", "cc-sim".into()) && !with("authorization", "Bearer cc-sim".into()));
        assert!(!has_real_key(&HeaderMap::new()));
    }
}
