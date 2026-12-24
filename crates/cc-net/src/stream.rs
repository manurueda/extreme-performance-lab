//! What it costs to stream an answer, when neither the model nor the network take part.
//!
//! A server on this computer sends events like those of the Messages API, with the sizes and the pauses that somebody
//! chose, and a client reads them. Both are here, so one clock sees both ends: how long an event is on its way, what
//! writing and reading it costs, and what is left of the pauses when it arrives. That is what remains when somebody
//! blames the terminal or the client for a slow answer.

use crate::arm::Site;
use crate::failure::{Failure, within};
use crate::http::{self, Ask, Version};
use crate::sse;
use crate::target::Target;
use crate::tcp;
use crate::units::{Dice, ms};
use http_body_util::BodyExt;
use lab_core::measure::{Measure, Unit};
use std::io::{self, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// What to send.
#[derive(Debug, Clone)]
pub struct Script {
    /// How many pieces of text.
    pub events: usize,
    /// How many bytes of text in each. When they end, they begin again.
    pub sizes: Vec<usize>,
    /// How long to wait before each. When they end, they begin again.
    pub gaps: Vec<Duration>,
    /// How long the server gathers events to send them together. Nothing: each one goes on its own.
    pub gather: Option<Duration>,
}

/// What the server knows of one event.
#[derive(Debug, Clone, Copy)]
struct Sent {
    /// When it gave it to the system.
    at: Instant,
    /// What writing it as JSON took.
    writing: Duration,
}

/// How long either side waits for the other one, on top of the pauses.
const PATIENCE: Duration = Duration::from_secs(10);

/// Sends one answer to whoever comes first, and then says when each event went.
struct Server {
    address: SocketAddr,
    sent: mpsc::Receiver<io::Result<Vec<Sent>>>,
}

impl Server {
    fn start(script: Script) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let (tell, sent) = mpsc::channel();
        // It ends by itself: it serves once, and neither waiting for somebody nor writing to them goes on forever.
        std::thread::Builder::new().name("events".to_owned()).spawn(move || {
            let served = crate::upload::accept(&listener, PATIENCE).and_then(|stream| serve(stream, &script));
            let _ = tell.send(served);
        })?;
        Ok(Self { address, sent })
    }
}

fn serve(mut stream: TcpStream, script: &Script) -> io::Result<Vec<Sent>> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    crate::upload::read_head(&mut stream)?;
    stream.write_all(
        b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncache-control: no-cache\r\ntransfer-encoding: chunked\r\n\r\n",
    )?;
    let sizes = script.sizes.iter().copied().cycle().take(script.events);
    let mut gaps = script.gaps.iter().copied().cycle();
    let mut sent: Vec<Sent> = Vec::with_capacity(script.events + 6);
    // What is waiting to go, and the cost of writing each event in it.
    let (mut waiting, mut costs) = (Vec::new(), Vec::new());
    let mut due = Instant::now();
    let mut oldest = due;
    let mut send = |waiting: &mut Vec<u8>, costs: &mut Vec<Duration>| -> io::Result<()> {
        let mut chunk = format!("{:x}\r\n", waiting.len()).into_bytes();
        chunk.append(waiting);
        chunk.extend_from_slice(b"\r\n");
        let at = Instant::now();
        stream.write_all(&chunk)?;
        sent.extend(costs.drain(..).map(|writing| Sent { at, writing }));
        Ok(())
    };
    for (name, data) in sse::answer(sizes) {
        if name == "content_block_delta" {
            due += gaps.next().unwrap_or_default();
            // What waits goes when its time ends, even if the next event is not there yet.
            if let Some(gather) = script.gather.filter(|_| !waiting.is_empty())
                && oldest + gather < due
            {
                sleep_until(oldest + gather);
                send(&mut waiting, &mut costs)?;
            }
            sleep_until(due);
        }
        let before = Instant::now();
        if waiting.is_empty() {
            oldest = before;
        }
        waiting.extend(sse::write(name, &data));
        costs.push(before.elapsed());
        if script.gather.is_none_or(|gather| oldest.elapsed() >= gather) {
            send(&mut waiting, &mut costs)?;
        }
    }
    if !waiting.is_empty() {
        send(&mut waiting, &mut costs)?;
    }
    stream.write_all(b"0\r\n\r\n")?;
    Ok(sent)
}

fn sleep_until(due: Instant) {
    std::thread::sleep(due.saturating_duration_since(Instant::now()));
}

/// One event, as the client saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    /// When the piece that ended it came.
    pub at: Instant,
    /// What finding it and reading its JSON took.
    pub reading: Duration,
    /// Which piece it came in.
    pub piece: usize,
}

/// Reads an answer from this server until it ends. One that is cut before `message_stop` is a failure.
pub async fn follow(target: &Target, address: SocketAddr, limit: Duration) -> Result<Vec<Seen>, Failure> {
    within(limit, async {
        let (stream, _) = tcp::connect(address, None).await?;
        let mut session = http::open(stream, Version::One).await?;
        let mut body = session.stream(&Ask::get(target)).await?.into_body();
        let mut parser = sse::Parser::default();
        let mut seen = Vec::new();
        let mut ended = false;
        let mut piece = 0;
        while let Some(frame) = body.frame().await {
            let frame = frame.map_err(|problem| Failure::http(&problem))?;
            let Some(data) = frame.data_ref() else { continue };
            let at = Instant::now();
            let events = parser.push(data).map_err(|_| Failure::new("an event that is too large"))?;
            // Finding the events is work for all of them, so each one takes its part.
            let finding = at.elapsed() / u32::try_from(events.len().max(1)).unwrap_or(u32::MAX);
            for event in &events {
                let before = Instant::now();
                let value: serde_json::Value =
                    serde_json::from_str(&event.data).map_err(|_| Failure::new("an event that is not JSON"))?;
                ended |= value["type"] == "message_stop";
                seen.push(Seen { at, reading: finding + before.elapsed(), piece });
            }
            piece += 1;
        }
        if ended { Ok(seen) } else { Err(Failure::new("closed before it ended")) }
    })
    .await
}

/// Streams this script once, and adds what was seen to the measure.
async fn once(script: &Script, measure: &mut Measure) -> Result<(), Failure> {
    let server = Server::start(script.clone()).map_err(|problem| Failure::io(&problem))?;
    let target: Target = format!("http://{}/events", server.address).parse().map_err(Failure::new)?;
    let pauses: Duration = script.gaps.iter().cycle().take(script.events).sum();
    let start = Instant::now();
    let seen = follow(&target, server.address, pauses + PATIENCE).await?;
    // The server says it right after its last byte, that we have.
    let sent = server.sent.recv_timeout(PATIENCE).map_err(|_| Failure::timed_out())?;
    let sent = sent.map_err(|problem| Failure::io(&problem))?;
    if sent.len() != seen.len() {
        return Err(Failure::new("not every event that was sent came"));
    }
    measure.sample("first_event_ms", Unit::Ms, ms(seen[0].at - start));
    for (sent, seen) in sent.iter().zip(&seen) {
        measure.sample("serialise_ms", Unit::Ms, ms(sent.writing));
        measure.sample("parse_ms", Unit::Ms, ms(seen.reading));
        measure.sample("delivery_ms", Unit::Ms, ms(seen.at.saturating_duration_since(sent.at)));
    }
    for two in sent.windows(2) {
        measure.sample("sent_gap_ms", Unit::Ms, ms(two[1].at - two[0].at));
    }
    for two in seen.windows(2) {
        measure.sample("event_gap_ms", Unit::Ms, ms(two[1].at - two[0].at));
    }
    for piece in seen.chunk_by(|one, other| one.piece == other.piece) {
        measure.sample("events_per_chunk", Unit::Count, piece.len() as f64);
    }
    let arrivals: Vec<_> = seen.chunk_by(|one, other| one.piece == other.piece).map(|piece| piece[0].at).collect();
    for two in arrivals.windows(2) {
        measure.sample("chunk_gap_ms", Unit::Ms, ms(two[1] - two[0]));
    }
    Ok(())
}

/// Streams each script this many times, taking turns, and says what was seen of each.
pub async fn run(
    scripts: &[Script],
    rounds: u32,
    seed: u64,
    site: &Site,
    stop: &mut (impl Future<Output = ()> + Unpin),
) -> (Vec<Measure>, bool) {
    let mut arms: Vec<_> = scripts
        .iter()
        .map(|script| {
            let gather = script.gather.map_or("none".to_owned(), |time| format!("{}ms", ms(time)));
            let measure = site
                .measure("net.stream", "localhost", Some(Ipv4Addr::LOCALHOST.into()), "ipv4", None)
                .label("coalescing", gather);
            (script, measure)
        })
        .collect();
    let mut dice = Dice::new(seed);
    let mut order: Vec<usize> = (0..arms.len()).collect();
    let work = async {
        for _ in 0..rounds {
            dice.shuffle(&mut order);
            for at in &order {
                let (script, measure) = &mut arms[*at];
                if let Err(failure) = once(script, measure).await {
                    measure.failed(failure.0);
                }
            }
        }
    };
    let stopped = tokio::select! {
        () = work => false,
        () = stop => true,
    };
    (arms.into_iter().map(|(_, measure)| measure).collect(), stopped)
}
