//! The page while runs go on: a server that only this computer can reach, that only reads, and that says when there is
//! something new.

use super::{Builder, Data, html, policy};
use crate::run::{self, RunReport};
use anyhow::{Context, Result};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use futures_util::Stream;
use jiff::Timestamp;
use lab_core::RunId;
use lab_core::lab::Lab;
use lab_stats::Bootstrap;
use lab_store::{Raw, Store};
use std::collections::BTreeMap;
use std::convert::Infallible;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};

/// How many pages can wait for news at once.
const WAITING: usize = 64;
/// How many reports of runs are kept.
const KEPT: usize = 64;

/// How to serve it.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// The port, on 127.0.0.1. With 0, any that is free.
    pub port: u16,
    /// How often to look for something new.
    pub every: Duration,
    /// How to work out the intervals.
    pub bootstrap: Bootstrap,
}

impl Default for Options {
    fn default() -> Self {
        Self { port: 8787, every: Duration::from_secs(1), bootstrap: Bootstrap::default() }
    }
}

/// What is ready to be sent.
struct Ready {
    version: u64,
    page: String,
    json: String,
}

struct Shared {
    /// The names by which a browser of this computer calls us.
    hosts: Vec<String>,
    ready: watch::Receiver<Arc<Ready>>,
    lab: Lab,
    kept: Mutex<BTreeMap<RunId, (u64, Arc<String>)>>,
    waiting: Arc<Semaphore>,
}

/// A dashboard that is being served. When this goes, so does it.
#[derive(Debug)]
pub struct Dashboard {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    server: tokio::task::JoinHandle<()>,
    looker: Option<std::thread::JoinHandle<()>>,
}

impl Dashboard {
    /// Where it is.
    pub fn address(&self) -> SocketAddr {
        self.address
    }
}

impl Drop for Dashboard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.server.abort();
        if let Some(looker) = self.looker.take() {
            looker.thread().unpark();
            // It ends when it has finished what it is working out.
            let _ = looker.join();
        }
    }
}

/// Serves the dashboard of this lab until what this returns goes.
pub async fn serve(lab: &Lab, options: Options) -> Result<Dashboard> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, options.port))
        .await
        .with_context(|| format!("port {} of 127.0.0.1", options.port))?;
    let address = listener.local_addr()?;

    let mut builder = Builder::new(lab, options.bootstrap)?;
    let (builder, first) = tokio::task::spawn_blocking(move || -> Result<_> {
        let first = builder.look(true, Timestamp::now())?.context("the first look finds something new")?;
        Ok((builder, ready(&first)?))
    })
    .await??;
    let (news, receiver) = watch::channel(Arc::new(first));
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let looker = std::thread::Builder::new()
        .name("looker".into())
        .spawn(move || look(builder, options.every, &news, &stopped))
        .context("a thread to look for what is new")?;

    let port = address.port();
    let shared = Arc::new(Shared {
        hosts: ["127.0.0.1", "localhost"].iter().map(|name| format!("{name}:{port}")).collect(),
        ready: receiver,
        lab: lab.clone(),
        kept: Mutex::new(BTreeMap::new()),
        waiting: Arc::new(Semaphore::new(WAITING)),
    });
    let app = Router::new()
        .route("/", get(page))
        .route("/api/data", get(data))
        .route("/api/run/{run}", get(one_run))
        .route("/api/events", get(events))
        .layer(from_fn_with_state(Arc::clone(&shared), guard))
        .with_state(shared);
    let server = tokio::spawn(async move {
        if let Err(problem) = axum::serve(listener, app).await {
            eprintln!("cc-report: the server stopped: {problem}");
        }
    });
    Ok(Dashboard { address, stop, server, looker: Some(looker) })
}

fn ready(data: &Data) -> Result<Ready> {
    Ok(Ready { version: data.version, page: html(data)?, json: serde_json::to_string(data)? })
}

/// Looks again and again for something new, and rests longer if looking takes long.
fn look(mut builder: Builder, every: Duration, news: &watch::Sender<Arc<Ready>>, stop: &AtomicBool) {
    let mut said = String::new();
    let mut rest = every;
    while !stop.load(Ordering::Relaxed) {
        std::thread::park_timeout(rest);
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let start = Instant::now();
        let found = builder.look(true, Timestamp::now()).and_then(|data| data.map(|data| ready(&data)).transpose());
        match found {
            Ok(Some(ready)) => {
                news.send_replace(Arc::new(ready));
                said.clear();
            }
            Ok(None) => said.clear(),
            // What is there stays, and the same problem is said once.
            Err(problem) => {
                let words = format!("{problem:#}");
                if words != said {
                    eprintln!("cc-report: {words}");
                    said = words;
                }
            }
        }
        rest = every.max(start.elapsed() * 4);
    }
}

/// Lets in only who asks for this computer by its name, to read. A page of somebody else can make its own name lead
/// here, and then the browser says that name: so it gets nothing.
async fn guard(State(shared): State<Arc<Shared>>, request: Request, next: Next) -> Response {
    let mut hosts = request.headers().get_all(header::HOST).iter();
    let host = hosts.next().and_then(|host| host.to_str().ok()).map(str::to_ascii_lowercase);
    let known = host.is_some_and(|host| shared.hosts.contains(&host)) && hosts.next().is_none();
    let named = request.uri().authority().is_none_or(|one| shared.hosts.contains(&one.as_str().to_ascii_lowercase()));
    let mut response = if !(known && named) {
        (StatusCode::MISDIRECTED_REQUEST, "this is only for 127.0.0.1\n").into_response()
    } else if !matches!(*request.method(), Method::GET | Method::HEAD) {
        (StatusCode::METHOD_NOT_ALLOWED, "this only reads\n").into_response()
    } else {
        next.run(request).await
    };
    let headers = response.headers_mut();
    let policy = format!("{}; frame-ancestors 'none'", policy(true));
    if let Ok(policy) = HeaderValue::from_str(&policy) {
        headers.insert(header::CONTENT_SECURITY_POLICY, policy);
    }
    for (name, value) in [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "no-referrer"),
        ("cache-control", "no-store"),
        ("cross-origin-resource-policy", "same-origin"),
        ("cross-origin-opener-policy", "same-origin"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

async fn page(State(shared): State<Arc<Shared>>) -> Html<String> {
    Html(shared.ready.borrow().page.clone())
}

fn json(text: String) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], text).into_response()
}

async fn data(State(shared): State<Arc<Shared>>) -> Response {
    json(shared.ready.borrow().json.clone())
}

async fn one_run(State(shared): State<Arc<Shared>>, Path(run): Path<String>) -> Response {
    let run = RunId::from(run);
    let version = shared.ready.borrow().version;
    let known = shared.kept.lock().unwrap_or_else(PoisonError::into_inner).get(&run).cloned();
    if let Some((_, text)) = known.filter(|(of, _)| *of == version) {
        return json(text.as_ref().clone());
    }
    let (lab, name) = (shared.lab.clone(), run.clone());
    let found = tokio::task::spawn_blocking(move || -> Result<Option<RunReport>> {
        let store = Store::open(&lab)?;
        match store.state(&name) {
            Err(lab_store::Error::NoRun(_)) => return Ok(None),
            Err(problem) => return Err(problem.into()),
            Ok((Raw::Here | Raw::Away | Raw::Gone | Raw::Never, _)) => {}
        }
        run::report(&store, &name, run::PIECES).map(Some)
    });
    let text = match found.await {
        Ok(Ok(Some(report))) => serde_json::to_string(&report).map_err(anyhow::Error::from),
        Ok(Ok(None)) => return (StatusCode::NOT_FOUND, "there is no such run\n").into_response(),
        Ok(Err(problem)) => Err(problem),
        Err(problem) => Err(problem.into()),
    };
    match text {
        Ok(text) => {
            let text = Arc::new(text);
            let mut kept = shared.kept.lock().unwrap_or_else(PoisonError::into_inner);
            if kept.len() >= KEPT {
                kept.clear();
            }
            kept.insert(run, (version, Arc::clone(&text)));
            json(text.as_ref().clone())
        }
        Err(problem) => {
            eprintln!("cc-report: {problem:#}");
            (StatusCode::INTERNAL_SERVER_ERROR, "it could not be read\n").into_response()
        }
    }
}

/// Says the version of the page now, and each time that there is another one.
async fn events(State(shared): State<Arc<Shared>>) -> Response {
    let Ok(place) = Arc::clone(&shared.waiting).try_acquire_owned() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "too many pages are open\n").into_response();
    };
    let mut news = shared.ready.clone();
    news.mark_changed();
    Sse::new(changes(news, place)).keep_alive(KeepAlive::new().interval(Duration::from_secs(15))).into_response()
}

fn changes(
    news: watch::Receiver<Arc<Ready>>,
    place: OwnedSemaphorePermit,
) -> impl Stream<Item = Result<Event, Infallible>> {
    futures_util::stream::unfold((news, place), |(mut news, place)| async move {
        news.changed().await.ok()?;
        let version = news.borrow_and_update().version;
        Some((Ok(Event::default().event("changed").data(version.to_string())), (news, place)))
    })
}
