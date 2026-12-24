//! The server that gets the telemetry.

use super::decode::{Encoding, decode};
use super::forward::Forwarder;
use super::prometheus::{self, Totals, own};
use super::{Signal, allow, normal};
use crate::recorder::Recorder;
use anyhow::Context as _;
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::header::{CONTENT_ENCODING, CONTENT_TYPE, HOST};
use axum::http::uri::Authority;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use lab_core::{Clock, SystemClock};
use opentelemetry_proto::tonic::collector::metrics::v1::{ExportMetricsPartialSuccess, ExportMetricsServiceResponse};
use prost::Message;
use std::io::Read as _;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// The largest request that we take, before and after taking it out of gzip. It is what the protocol recommends.
const LARGEST: usize = 64 << 20;

/// Where to listen, and where to send things on.
#[derive(Debug, Clone)]
pub struct Options {
    /// Where to listen. Only an address of this computer, and with port 0 any that is free.
    pub listen: SocketAddr,
    /// Another receiver that gets the same, without what is private.
    pub forward: Option<reqwest::Url>,
}

impl Default for Options {
    fn default() -> Self {
        Self { listen: ([127, 0, 0, 1], 0).into(), forward: None }
    }
}

/// What came.
#[derive(Debug, Default)]
struct Counts {
    taken: [AtomicU64; 3],
    refused: [AtomicU64; 3],
    /// Numbers that were empty.
    empty: AtomicU64,
}

#[derive(Debug)]
struct Shared {
    recorder: Arc<Recorder>,
    forwarder: Option<Forwarder>,
    counts: Counts,
    totals: Mutex<Totals>,
}

/// Somebody who gets telemetry. When this goes, so does it.
#[derive(Debug)]
pub struct Receiver {
    address: SocketAddr,
    shared: Arc<Shared>,
    stop: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
}

/// What a receiver has done.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Received {
    /// Requests that were taken.
    pub taken: u64,
    /// Requests that were not.
    pub refused: u64,
    /// What was sent on.
    pub forwarded: u64,
    /// What had to be sent on and was not.
    pub dropped: u64,
}

impl Receiver {
    /// Begins to listen. What comes goes to this recorder.
    pub async fn start(recorder: Arc<Recorder>, options: &Options) -> anyhow::Result<Self> {
        anyhow::ensure!(options.listen.ip().is_loopback(), "{} is not an address of this computer", options.listen);
        let listener = TcpListener::bind(options.listen).await.with_context(|| options.listen.to_string())?;
        let address = listener.local_addr()?;
        if let Some(url) = &options.forward {
            let ours = url.port_or_known_default() == Some(address.port())
                && url.host_str().is_some_and(|host| ["localhost", "127.0.0.1", "[::1]"].contains(&host));
            anyhow::ensure!(!ours, "{url} is this same receiver, and it would send everything to itself");
        }
        let forwarder = options.forward.as_ref().map(Forwarder::start).transpose()?;
        let shared = Arc::new(Shared { recorder, forwarder, counts: Counts::default(), totals: Mutex::default() });
        let take = |signal: Signal| {
            post(move |State(shared): State<Arc<Shared>>, headers: HeaderMap, body: Bytes| async move {
                shared.take(signal, &headers, &body)
            })
        };
        let mut router = Router::new()
            .route("/metrics", get(|State(shared): State<Arc<Shared>>| async move { shared.metrics() }))
            .route("/healthz", get(|| async { "ok\n" }));
        for signal in Signal::ALL {
            router = router.route(signal.path(), take(signal));
        }
        let router = router.layer(DefaultBodyLimit::max(LARGEST)).layer(from_fn(guard)).with_state(shared.clone());
        let (stop, stopped) = oneshot::channel::<()>();
        let task = tokio::spawn(async move {
            let served = axum::serve(listener, router).with_graceful_shutdown(async {
                let _ = stopped.await;
            });
            if let Err(problem) = served.await {
                eprintln!("cc-profiler: nobody receives telemetry any more: {problem}");
            }
        });
        Ok(Self { address, shared, stop: Some(stop), task })
    }

    /// Where it listens.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// What `OTEL_EXPORTER_OTLP_ENDPOINT` has to say.
    pub fn url(&self) -> String {
        format!("http://{}", self.address)
    }

    /// Finishes what has come and what has to be sent on, for as long as this, and stops.
    pub async fn stop(mut self, patience: Duration) -> Received {
        drop(self.stop.take());
        // A connection that says nothing more would keep it here for ever.
        if tokio::time::timeout(patience.min(Duration::from_secs(1)), &mut self.task).await.is_err() {
            self.task.abort();
            let _ = (&mut self.task).await;
        }
        let shared = self.shared.clone();
        drop(self);
        let mut received = shared.received();
        // Nobody else has it any more, unless a connection is still being told to go.
        if let Ok(Shared { forwarder: Some(forwarder), .. }) = Arc::try_unwrap(shared) {
            let counts = forwarder.stop(patience).await;
            received.forwarded = counts.sent.load(Ordering::Relaxed);
            received.dropped = counts.dropped.load(Ordering::Relaxed);
        }
        received
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Shared {
    fn received(&self) -> Received {
        let sum = |all: &[AtomicU64; 3]| all.iter().map(|one| one.load(Ordering::Relaxed)).sum();
        let of = |get: fn(&super::forward::Counts) -> &AtomicU64| {
            self.forwarder.as_ref().map_or(0, |forwarder| get(forwarder.counts()).load(Ordering::Relaxed))
        };
        Received {
            taken: sum(&self.counts.taken),
            refused: sum(&self.counts.refused),
            forwarded: of(|counts| &counts.sent),
            dropped: of(|counts| &counts.dropped),
        }
    }

    fn take(&self, signal: Signal, headers: &HeaderMap, body: &[u8]) -> Response {
        let heard = SystemClock.now();
        let answer = self.read(signal, headers, body, heard);
        let counts = if answer.is_ok() { &self.counts.taken } else { &self.counts.refused };
        counts[signal as usize].fetch_add(1, Ordering::Relaxed);
        answer.unwrap_or_else(|refusal| refusal)
    }

    #[allow(clippy::result_large_err, reason = "both are the answer")]
    fn read(
        &self,
        signal: Signal,
        headers: &HeaderMap,
        body: &[u8],
        heard: lab_core::Stamp,
    ) -> Result<Response, Response> {
        let kind = headers.get(CONTENT_TYPE).and_then(|value| value.to_str().ok()).unwrap_or_default();
        let Some(encoding) = Encoding::of(kind) else {
            let what = "it has to be application/x-protobuf or application/json\n";
            return Err((StatusCode::UNSUPPORTED_MEDIA_TYPE, what).into_response());
        };
        let zipped;
        let body = match headers.get(CONTENT_ENCODING).map(HeaderValue::as_bytes) {
            None | Some(b"identity") => body,
            Some(b"gzip") => {
                zipped = unzip(body).map_err(|(status, what)| refuse(status, encoding, &what))?;
                &zipped[..]
            }
            Some(_) => return Err(refuse(StatusCode::UNSUPPORTED_MEDIA_TYPE, encoding, "only gzip is understood")),
        };
        let (mut request, empty) =
            decode(signal, encoding, body).map_err(|what| refuse(StatusCode::BAD_REQUEST, encoding, &what))?;
        // Nothing goes anywhere before this.
        allow::clean(&mut request);
        let events = normal::events(&request, heard);
        if signal == Signal::Metrics {
            self.totals.lock().unwrap_or_else(PoisonError::into_inner).add(&events);
        }
        if let Err(problem) = self.recorder.record_all(events) {
            // Whoever sent it keeps it and tries again.
            return Err(refuse(StatusCode::SERVICE_UNAVAILABLE, encoding, &problem.to_string()));
        }
        if let Some(forwarder) = &self.forwarder {
            forwarder.send(signal, request.encode());
        }
        self.counts.empty.fetch_add(empty, Ordering::Relaxed);
        Ok(taken(encoding, empty))
    }

    fn metrics(&self) -> Response {
        let mut out = String::new();
        self.totals.lock().unwrap_or_else(PoisonError::into_inner).write(&mut out);
        let received = self.received();
        let count = |all: &[AtomicU64; 3], signal: Signal| all[signal as usize].load(Ordering::Relaxed);
        let labels = Signal::ALL.map(|signal| format!("{{signal=\"{}\"}}", signal.name()));
        let of =
            |all: &[AtomicU64; 3]| Signal::ALL.map(|signal| (labels[signal as usize].as_str(), count(all, signal)));
        let taken = of(&self.counts.taken);
        own(&mut out, "cc_profiler_requests_total", "counter", "Requests with telemetry that were taken.", &taken);
        let refused = of(&self.counts.refused);
        own(&mut out, "cc_profiler_refused_total", "counter", "Requests that were not.", &refused);
        let events = [("", self.recorder.written())];
        own(&mut out, "cc_profiler_events_total", "counter", "Events that were written down.", &events);
        if let Some(forwarder) = &self.forwarder {
            let waiting = [("", forwarder.counts().waiting.load(Ordering::Relaxed))];
            own(&mut out, "cc_profiler_forwarded_total", "counter", "Requests sent on.", &[("", received.forwarded)]);
            own(&mut out, "cc_profiler_dropped_total", "counter", "Requests not sent on.", &[("", received.dropped)]);
            own(&mut out, "cc_profiler_waiting", "gauge", "Requests that wait to be sent on.", &waiting);
        }
        ([(CONTENT_TYPE, HeaderValue::from_static(prometheus::CONTENT_TYPE))], out).into_response()
    }
}

/// Lets in only who asks for this computer by a name of its own. A page of somebody else can make its name lead here, and
/// then the browser says that name: so it can neither read our numbers nor write among them. Nobody can do that with a
/// number, nor with the name that containers have for the computer where they are.
async fn guard(request: Request, next: Next) -> Response {
    let mut hosts = request.headers().get_all(HOST).iter();
    let host = hosts.next().and_then(|host| host.to_str().ok()?.parse::<Authority>().ok());
    let ours = host.is_some_and(|host| {
        let name = host.host().trim_start_matches('[').trim_end_matches(']');
        ["localhost", "host.docker.internal"].iter().any(|one| name.eq_ignore_ascii_case(one))
            || name.parse::<IpAddr>().is_ok()
    });
    if ours && hosts.next().is_none() {
        next.run(request).await
    } else {
        (StatusCode::MISDIRECTED_REQUEST, "this is only for this computer\n").into_response()
    }
}

fn unzip(body: &[u8]) -> Result<Vec<u8>, (StatusCode, String)> {
    let mut whole = Vec::new();
    match flate2::read::MultiGzDecoder::new(body).take(LARGEST as u64 + 1).read_to_end(&mut whole) {
        Ok(_) if whole.len() > LARGEST => {
            Err((StatusCode::PAYLOAD_TOO_LARGE, format!("a request has at most {LARGEST} bytes")))
        }
        Ok(_) => Ok(whole),
        Err(problem) => Err((StatusCode::BAD_REQUEST, format!("this is not gzip: {problem}"))),
    }
}

/// `google.rpc.Status`, which is what an error has to be.
#[derive(Clone, PartialEq, Message)]
struct Status {
    #[prost(int32, tag = "1")]
    code: i32,
    #[prost(string, tag = "2")]
    message: String,
}

fn refuse(status: StatusCode, encoding: Encoding, message: &str) -> Response {
    // INVALID_ARGUMENT, or UNAVAILABLE for what may go well another time.
    let code = if status == StatusCode::SERVICE_UNAVAILABLE { 14 } else { 3 };
    let body = match encoding {
        Encoding::Protobuf => Status { code, message: message.to_owned() }.encode_to_vec(),
        Encoding::Json => serde_json::json!({ "code": code, "message": message }).to_string().into_bytes(),
    };
    (status, [(CONTENT_TYPE, HeaderValue::from_static(encoding.content_type()))], Body::from(body)).into_response()
}

/// Everything is well, or nearly.
fn taken(encoding: Encoding, empty: u64) -> Response {
    let message = "a number has no value that we understand";
    let body = match (encoding, empty) {
        (Encoding::Protobuf, 0) => Vec::new(),
        (Encoding::Json, 0) => b"{}".to_vec(),
        (Encoding::Protobuf, _) => {
            let rejected_data_points = i64::try_from(empty).unwrap_or(i64::MAX);
            let partial = ExportMetricsPartialSuccess { rejected_data_points, error_message: message.to_owned() };
            ExportMetricsServiceResponse { partial_success: Some(partial) }.encode_to_vec()
        }
        (Encoding::Json, _) => {
            let partial = serde_json::json!({ "rejectedDataPoints": empty.to_string(), "errorMessage": message });
            serde_json::json!({ "partialSuccess": partial }).to_string().into_bytes()
        }
    };
    ([(CONTENT_TYPE, HeaderValue::from_static(encoding.content_type()))], Body::from(body)).into_response()
}
