//! Sends the telemetry on to another receiver.
//!
//! It never makes whoever sends us something wait: what does not fit in the queue is dropped and counted.

use super::Signal;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, timeout};

/// How much may wait, in bytes and in requests.
const WAITING_BYTES: usize = 64 << 20;
const WAITING: usize = 4096;
/// How long we try with each one.
const PATIENCE: Duration = Duration::from_secs(300);
/// The longest wait between two tries.
const LONGEST_WAIT: Duration = Duration::from_secs(30);

/// What became of what had to be sent.
#[derive(Debug, Default)]
pub struct Counts {
    /// It arrived.
    pub sent: AtomicU64,
    /// It did not: there was no room, the other one did not want it, or nobody answered in time.
    pub dropped: AtomicU64,
    /// It is waiting.
    pub waiting: AtomicU64,
    /// Tries after the first one.
    pub again: AtomicU64,
}

struct Parcel {
    signal: Signal,
    body: Vec<u8>,
    _room: OwnedSemaphorePermit,
}

/// Somebody who sends on what we get.
#[derive(Debug)]
pub struct Forwarder {
    queue: mpsc::Sender<Parcel>,
    room: Arc<Semaphore>,
    counts: Arc<Counts>,
    task: JoinHandle<()>,
}

impl Forwarder {
    /// To the receiver with this address, as in `http://127.0.0.1:4318`.
    pub fn start(url: &reqwest::Url) -> anyhow::Result<Self> {
        anyhow::ensure!(matches!(url.scheme(), "http" | "https"), "{url} is not an address of http");
        let base = url.as_str().trim_end_matches('/').to_owned();
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(30))
            // Whoever is on this computer is not behind a proxy, and nobody else should get this without being named.
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let (queue, mut parcels) = mpsc::channel::<Parcel>(WAITING);
        let counts = Arc::new(Counts::default());
        let ours = counts.clone();
        let task = tokio::spawn(async move {
            while let Some(parcel) = parcels.recv().await {
                let sent = deliver(&client, &base, &parcel, &ours).await;
                if sent { &ours.sent } else { &ours.dropped }.fetch_add(1, Ordering::Relaxed);
                ours.waiting.fetch_sub(1, Ordering::Relaxed);
            }
        });
        Ok(Self { queue, room: Arc::new(Semaphore::new(WAITING_BYTES)), counts, task })
    }

    /// Puts this in the queue, as protobuf, if there is room.
    pub fn send(&self, signal: Signal, body: Vec<u8>) {
        let size = u32::try_from(body.len()).unwrap_or(u32::MAX);
        self.counts.waiting.fetch_add(1, Ordering::Relaxed);
        let queued = self
            .room
            .clone()
            .try_acquire_many_owned(size)
            .is_ok_and(|room| self.queue.try_send(Parcel { signal, body, _room: room }).is_ok());
        if !queued {
            self.counts.waiting.fetch_sub(1, Ordering::Relaxed);
            self.counts.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// What became of all of it until now.
    pub fn counts(&self) -> &Counts {
        &self.counts
    }

    /// Sends what is waiting, if it can be done in this time, and stops.
    pub async fn stop(self, patience: Duration) -> Arc<Counts> {
        let Self { queue, counts, mut task, .. } = self;
        drop(queue);
        if timeout(patience, &mut task).await.is_err() {
            task.abort();
            let left = counts.waiting.swap(0, Ordering::Relaxed);
            counts.dropped.fetch_add(left, Ordering::Relaxed);
        }
        counts
    }
}

async fn deliver(client: &reqwest::Client, base: &str, parcel: &Parcel, counts: &Counts) -> bool {
    let limit = Instant::now() + PATIENCE;
    let mut wait = Duration::from_millis(500);
    loop {
        let request = client
            .post(format!("{base}{}", parcel.signal.path()))
            .header("content-type", "application/x-protobuf")
            .body(parcel.body.clone());
        let after = match request.send().await {
            Ok(answer) if answer.status().is_success() => return true,
            // The protocol says which ones may be tried again. No other one.
            Ok(answer) if matches!(answer.status().as_u16(), 408 | 429 | 502 | 503 | 504) => retry_after(&answer),
            Ok(_) => return false,
            Err(_) => None,
        };
        // Not all at the same moment, if there are several of us.
        let pause = after.unwrap_or_else(|| wait.mul_f64(0.5 + 0.5 * share()));
        // The other one says how long, and it can be more than any clock can add.
        if pause > limit.saturating_duration_since(Instant::now()) {
            return false;
        }
        sleep(pause).await;
        wait = (wait * 2).min(LONGEST_WAIT);
        counts.again.fetch_add(1, Ordering::Relaxed);
    }
}

/// How long the other one wants us to wait: seconds, or a date.
fn retry_after(answer: &reqwest::Response) -> Option<Duration> {
    let said = answer.headers().get("retry-after")?.to_str().ok()?;
    if let Ok(seconds) = said.trim().parse() {
        return Some(Duration::from_secs(seconds));
    }
    let date = jiff::fmt::rfc2822::parse(said).ok()?.timestamp();
    Some(Duration::try_from(date.duration_since(jiff::Timestamp::now())).unwrap_or(Duration::ZERO))
}

/// Something from 0 to 1 that is not the same in two programs.
fn share() -> f64 {
    use std::hash::{BuildHasher, Hasher};
    let random = std::hash::RandomState::new().build_hasher().finish();
    random as f64 / u64::MAX as f64
}
