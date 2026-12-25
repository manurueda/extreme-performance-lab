//! Who gives the turns.
//!
//! There is a thread for each connection, which only listens, and one that decides ([`Queue::admit`]) each time that
//! somebody comes or goes, and now and then, because the machine changes too.

use crate::folder;
use crate::pool::Pool;
use crate::protocol::{self, Reply, Request};
use crate::queue::{Queue, Room};
use crate::services::Services;
use crate::status::{Status, Totals, Turn};
use anyhow::{Context, Result, bail};
use cc_host::{Sampler, TreeSampler};
use lab_core::event::{Body, Event, HostSample, Pressure, Source};
use lab_core::jsonl::Writer;
use lab_core::lab::Lab;
use lab_core::private::scrub;
use lab_core::{Clock, HostId, RunId, SystemClock};
use std::collections::BTreeMap;
use std::io::BufReader;
use std::net::Shutdown;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How many connections there can be at once. Each one has a thread.
const MOST: usize = 1024;

/// How old what we know of the machine may be when somebody has to be let in.
const FRESH: Duration = Duration::from_millis(500);

/// How long until somebody who waits is told again, if the reason is another one.
const AGAIN: Duration = Duration::from_secs(5);

/// When four fifths of the time go in waiting for the disk, one more build would nearly always find it taken: it would
/// make the others slower, and hardly begin before.
const DISK_LIMIT: f64 = 0.8;

/// How large the file of events may be before it begins again.
const EVENTS: u64 = 64 << 20;

/// Where the state of the machine comes from. A test can make it up.
pub type Machine = Box<dyn FnMut() -> HostSample + Send>;

/// How the server works.
pub struct Settings {
    /// The folder of the socket and of the jobserver.
    pub folder: PathBuf,
    /// Where the logs of the services go.
    pub logs: PathBuf,
    /// Where the events go, if anybody wants them.
    pub events: Option<PathBuf>,
    /// How many processors to give.
    pub cpus: u32,
    /// Memory that always stays free.
    pub memory_reserve: u64,
    /// Space on the disk that always stays free.
    pub disk_reserve: u64,
    /// From which share of the time waiting for a disk on nobody else begins. Nothing: that is not looked at.
    pub disk_limit: Option<f64>,
    /// End after this long without anybody.
    pub idle_exit: Option<Duration>,
    /// How the machine is.
    pub machine: Machine,
}

impl Settings {
    /// Those of a lab on this machine: all of its processors, and a tenth of its memory and 5 GiB of the disk free.
    pub fn of(lab: &Lab) -> Self {
        let cpus = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        let mut sampler = Sampler::new(lab.root());
        let first = sampler.sample();
        let total = first.memory_used_bytes.unwrap_or(0) + first.memory_available_bytes.unwrap_or(0);
        Self {
            folder: lab.sockets(),
            logs: lab.data().join("services"),
            events: Some(lab.data().join("resources.jsonl")),
            cpus: u32::try_from(cpus).unwrap_or(u32::MAX),
            memory_reserve: total / 10,
            disk_reserve: 5 << 30,
            disk_limit: Some(DISK_LIMIT),
            idle_exit: None,
            machine: Box::new(move || sampler.sample()),
        }
    }
}

/// Who gives the turns. It listens from the moment when it is made.
pub struct Server {
    shared: Arc<Shared>,
    listener: UnixListener,
    machine: Machine,
    /// While this file is open nobody else is the server.
    _claim: std::fs::File,
}

/// Something to end a server that runs in another thread.
#[derive(Clone)]
pub struct Stopper(Arc<Shared>);

impl Stopper {
    /// Ends it. What has a turn goes on without it.
    pub fn stop(&self) {
        self.0.stop();
    }

    /// Whether somebody of this run has a turn or waits for one. If not, all the events of that run are written.
    pub fn has(&self, run: &RunId) -> bool {
        self.0.lock().askers.values().any(|asker| asker.run.as_ref() == Some(run))
    }
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    services: Services,
    socket: PathBuf,
    began: Instant,
    next: AtomicU64,
    cpus: u32,
    memory_reserve: u64,
    disk_reserve: u64,
    disk_limit: Option<f64>,
    idle_exit: Option<Duration>,
    host: Option<HostId>,
}

struct State {
    queue: Queue,
    pool: Pool,
    /// Everybody who has asked for a turn, by their number.
    askers: BTreeMap<u64, Asker>,
    /// How many are connected.
    connected: usize,
    /// The last time that nobody was.
    quiet: Instant,
    machine: HostSample,
    /// When we looked at it.
    looked: Option<Instant>,
    events: Option<Writer>,
    totals: Totals,
    over: bool,
}

struct Asker {
    answer: UnixStream,
    label: String,
    run: Option<RunId>,
    /// Why they were told that they wait, and when.
    told: Option<(String, Instant)>,
    tree: Option<TreeSampler>,
    exit_code: Option<i32>,
}

impl Server {
    /// Takes the folder and listens in it. Nothing if another server is there already.
    pub fn bind(settings: Settings) -> Result<Option<Self>> {
        folder::prepare(&settings.folder)?;
        let Some(claim) = folder::claim(&settings.folder)? else { return Ok(None) };
        if settings.cpus == 0 || settings.cpus > crate::pool::MOST {
            bail!("the processors go from 1 to {}", crate::pool::MOST);
        }
        let mut pool = Pool::new(settings.folder.join("jobserver"))?;
        pool.set(settings.cpus, true);
        let socket = folder::socket(&settings.folder);
        // Of a server that ended badly: we have the claim, so nobody listens there.
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket).with_context(|| format!("{}", socket.display()))?;
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
        let events = settings.events.map(open_events).transpose()?;
        let state = State {
            queue: Queue::default(),
            pool,
            askers: BTreeMap::new(),
            connected: 0,
            quiet: Instant::now(),
            machine: HostSample::default(),
            looked: None,
            events,
            totals: Totals::default(),
            over: false,
        };
        let shared = Shared {
            state: Mutex::new(state),
            changed: Condvar::new(),
            services: Services::new(settings.logs),
            socket,
            began: Instant::now(),
            next: AtomicU64::new(1),
            cpus: settings.cpus,
            memory_reserve: settings.memory_reserve,
            disk_reserve: settings.disk_reserve,
            disk_limit: settings.disk_limit,
            idle_exit: settings.idle_exit,
            host: cc_host::host_id(),
        };
        Ok(Some(Self { shared: Arc::new(shared), listener, machine: settings.machine, _claim: claim }))
    }

    /// Something to end it from another thread.
    pub fn stopper(&self) -> Stopper {
        Stopper(Arc::clone(&self.shared))
    }

    /// Gives turns until somebody ends it, or nobody has come for as long as the settings say.
    pub fn run(self) -> Result<()> {
        let Self { shared, listener, mut machine, _claim } = self;
        let decider = Arc::clone(&shared);
        let decider = std::thread::spawn(move || decider.decide(&mut machine));
        for stream in listener.incoming() {
            if shared.lock().over {
                break;
            }
            match stream {
                Ok(stream) => shared.accept(stream),
                // Too many files are open, or something of this kind. It does not get better by hurrying.
                Err(problem) => {
                    eprintln!("cannot listen: {problem}");
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
        // Whoever comes from now on finds nobody, and starts another one when we have gone.
        let _ = std::fs::remove_file(&shared.socket);
        shared.services.stop();
        let _ = decider.join();
        for asker in shared.lock().askers.values() {
            let _ = asker.answer.shutdown(Shutdown::Both);
        }
        Ok(())
    }
}

fn open_events(path: PathBuf) -> Result<Writer> {
    if std::fs::metadata(&path).is_ok_and(|file| file.len() > EVENTS) {
        std::fs::rename(&path, path.with_extension("old.jsonl")).with_context(|| format!("{}", path.display()))?;
    }
    Ok(Writer::open(path)?)
}

impl Shared {
    /// Whatever somebody who panicked left is good: nothing is left half done between two lines that can panic.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stop(&self) {
        self.lock().over = true;
        self.changed.notify_all();
        // It waits for somebody to come, so somebody comes.
        let _ = UnixStream::connect(&self.socket);
    }

    /// Since the server is there. The queue counts from it.
    fn now(&self) -> Duration {
        self.began.elapsed()
    }

    fn accept(self: &Arc<Self>, stream: UnixStream) {
        if folder::same_user(&stream) != Some(true) {
            return;
        }
        // Somebody who does not read must not stop the others.
        if stream.set_write_timeout(Some(Duration::from_secs(1))).is_err() {
            return;
        }
        {
            let mut state = self.lock();
            if state.connected >= MOST {
                drop(state);
                let _ = protocol::write(&stream, &Reply::Refused { problem: "too many are connected".into() });
                return;
            }
            state.connected += 1;
        }
        let shared = Arc::clone(self);
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        std::thread::spawn(move || {
            if let Err(problem) = shared.listen(number, &stream) {
                let _ = protocol::write(&stream, &Reply::Refused { problem: format!("{problem:#}") });
            }
            shared.leave(number);
        });
    }

    /// Listens to somebody until they close.
    fn listen(&self, number: u64, stream: &UnixStream) -> Result<()> {
        let mut from = BufReader::new(stream);
        let mut asked = false;
        while let Some(request) = protocol::read::<Request>(&mut from)? {
            match request {
                Request::Acquire { .. } | Request::Hold { .. } if asked => bail!("a connection asks for one thing"),
                Request::Acquire { cpus, memory_bytes, label, run } => {
                    asked = true;
                    let label: String = scrub(&label).chars().take(200).collect();
                    let asker = Asker {
                        answer: stream.try_clone()?,
                        label: label.clone(),
                        run: run.map(RunId::new),
                        told: None,
                        tree: None,
                        exit_code: None,
                    };
                    let mut state = self.lock();
                    self.event(&mut state, asker.run.clone(), Body::BuildQueued { ticket: number, label });
                    state.askers.insert(number, asker);
                    state.queue.arrive(number, cpus, memory_bytes, self.now());
                    state.totals.asked += 1;
                    drop(state);
                    self.changed.notify_all();
                }
                Request::Started { pid } => {
                    if let Some(asker) = self.lock().askers.get_mut(&number) {
                        asker.tree = Some(TreeSampler::new(asker.label.clone(), pid));
                    }
                }
                Request::Finished { exit_code } => {
                    if let Some(asker) = self.lock().askers.get_mut(&number) {
                        asker.exit_code = exit_code;
                    }
                }
                Request::Hold { name, spec } => {
                    asked = true;
                    self.services.hold(number, &name, spec, stream.try_clone()?)?;
                }
                Request::Status => protocol::write(stream, &Reply::Status(Box::new(self.status())))?,
                Request::Stop => {
                    let busy = {
                        let state = self.lock();
                        !state.askers.is_empty()
                    } || !self.services.is_empty();
                    if busy {
                        bail!("somebody has a turn, waits for one, or uses a service");
                    }
                    protocol::write(stream, &Reply::Stopping)?;
                    self.stop();
                }
            }
        }
        Ok(())
    }

    /// Somebody has closed, or died, which is the same.
    fn leave(&self, number: u64) {
        self.services.release(number);
        let mut state = self.lock();
        state.connected = state.connected.saturating_sub(1);
        state.quiet = Instant::now();
        if let Some(asker) = state.askers.remove(&number) {
            if state.queue.leave(number) {
                if asker.exit_code != Some(0) {
                    state.totals.failed += 1;
                }
                let body = Body::BuildFinished { ticket: number, label: asker.label, exit_code: asker.exit_code };
                self.event(&mut state, asker.run, body);
            } else {
                state.totals.gave_up += 1;
                let text = format!("ticket {number} went before its turn");
                self.event(&mut state, asker.run, Body::Note { text });
            }
        }
        drop(state);
        self.changed.notify_all();
    }

    fn event(&self, state: &mut State, run: Option<RunId>, body: Body) {
        let Some(writer) = &mut state.events else { return };
        let mut event = Event::new(SystemClock.now(), Source::Resources, body);
        event.run_id = run;
        event.host_id.clone_from(&self.host);
        if let Err(problem) = writer.write(&event) {
            // The turns matter more than the notes about them.
            eprintln!("no more events: {problem}");
            state.events = None;
        }
    }

    /// Gives turns, until the server ends.
    fn decide(&self, machine: &mut Machine) {
        let mut state = self.lock();
        while !state.over {
            // How often to look at the machine: often if somebody waits, now and then if somebody works.
            let often = match (state.queue.waiting().is_empty(), state.queue.active().is_empty()) {
                (false, _) => FRESH,
                (true, false) => 4 * FRESH,
                (true, true) => Duration::MAX,
            };
            if state.looked.is_none_or(|looked| looked.elapsed() >= often) {
                // Looking takes a few milliseconds, and nobody has to wait for that.
                let mut trees: Vec<_> =
                    state.askers.iter_mut().filter_map(|(number, asker)| Some((*number, asker.tree.take()?))).collect();
                drop(state);
                let sample = machine();
                let used: Vec<_> = trees.iter_mut().map(|(_, tree)| tree.sample()).collect();
                state = self.lock();
                for ((number, tree), used) in trees.into_iter().zip(used) {
                    if let Some(memory) = used.footprint_bytes.or(used.rss_bytes) {
                        state.queue.uses(number, memory);
                    }
                    if let Some(asker) = state.askers.get_mut(&number) {
                        asker.tree.get_or_insert(tree);
                    }
                }
                state.machine = sample;
                state.looked = Some(Instant::now());
            }
            self.admit(&mut state);
            let settled = self.settle(&mut state);
            let idle = state.connected == 0 && self.services.is_empty();
            if idle && self.idle_exit.is_some_and(|limit| state.quiet.elapsed() >= limit) {
                drop(state);
                self.stop();
                return;
            }
            // Those with a turn have something of the jobserver that has to come back, those that wait depend on the
            // machine, and without either there is nothing to do until somebody comes.
            let pause = match (settled, state.queue.waiting().is_empty()) {
                (false, _) => Duration::from_millis(20),
                (true, false) => FRESH,
                (true, true) => Duration::from_secs(1),
            };
            state = self.changed.wait_timeout(state, pause).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    fn admit(&self, state: &mut State) {
        let machine = &state.machine;
        let room = Room {
            cpus: self.cpus,
            memory_available: machine.memory_available_bytes,
            memory_reserve: self.memory_reserve,
            pressure: machine.memory_pressure,
            thermal: machine.thermal,
            disk_free: machine.disk_free_bytes,
            disk_reserve: self.disk_reserve,
            disk_waiting: machine.disk_waiting,
            disk_limit: self.disk_limit,
        };
        let jobserver = state.pool.path().display().to_string();
        for one in state.queue.admit(&room, self.now()) {
            let waited = one.began.saturating_sub(one.since);
            state.totals.granted += 1;
            state.totals.waited_s += waited.as_secs_f64();
            let Some(asker) = state.askers.get(&one.ticket) else { continue };
            let (label, run) = (asker.label.clone(), asker.run.clone());
            let reply = Reply::Granted {
                ticket: one.ticket,
                cpus: one.cpus,
                waited_ms: waited.as_secs_f64() * 1e3,
                jobserver: jobserver.clone(),
            };
            let body = Body::BuildStarted { ticket: one.ticket, label, cpus: one.cpus, memory_bytes: one.memory };
            // The event goes first, so that nobody ends before they began.
            self.event(state, run, body);
            self.say(state, one.ticket, &reply);
        }
        let news: Vec<_> = state
            .queue
            .waiting()
            .iter()
            .enumerate()
            .filter(|(_, one)| {
                // The reason can change all the time, as when it is how much memory is left.
                state.askers.get(&one.ticket).is_some_and(|asker| {
                    asker.told.as_ref().is_none_or(|(why, when)| *why != one.why && when.elapsed() >= AGAIN)
                })
            })
            .map(|(ahead, one)| (one.ticket, ahead, one.why.clone()))
            .collect();
        for (ticket, ahead, why) in news {
            if let Some(asker) = state.askers.get_mut(&ticket) {
                asker.told = Some((why.clone(), Instant::now()));
            }
            self.say(state, ticket, &Reply::Queued { ticket, ahead, why });
        }
    }

    /// Answers somebody. If they do not read it they are gone, and their thread finds out.
    fn say(&self, state: &State, ticket: u64, reply: &Reply) {
        if let Some(asker) = state.askers.get(&ticket)
            && protocol::write(&asker.answer, reply).is_err()
        {
            let _ = asker.answer.shutdown(Shutdown::Both);
        }
    }

    /// Leaves in the jobserver what the turns do not have. Whether it is done.
    fn settle(&self, state: &mut State) -> bool {
        let left = self.cpus.saturating_sub(state.queue.reserved());
        // When memory is short, fewer compilers at once give some back. The one of each turn is always there.
        let wanted = match state.machine.memory_pressure {
            Some(Pressure::Critical) => 0,
            Some(Pressure::Warning) => left / 2,
            _ => left,
        };
        let idle = state.queue.active().is_empty();
        state.pool.set(if idle { self.cpus } else { wanted }, idle)
    }

    fn status(&self) -> Status {
        let services = self.services.status();
        let state = self.lock();
        let now = self.now();
        let label = |ticket: u64| state.askers.get(&ticket).map(|asker| asker.label.clone()).unwrap_or_default();
        Status {
            pid: std::process::id(),
            up_s: now.as_secs_f64(),
            cpus: self.cpus,
            cpus_reserved: state.queue.reserved(),
            tokens: state.pool.around(),
            tokens_free: state.pool.free(),
            memory_reserve_bytes: self.memory_reserve,
            machine: state.machine.clone(),
            active: state
                .queue
                .active()
                .iter()
                .map(|one| Turn {
                    ticket: one.ticket,
                    label: label(one.ticket),
                    cpus: one.cpus,
                    memory_bytes: one.memory,
                    memory_used_bytes: one.uses,
                    for_s: now.saturating_sub(one.began).as_secs_f64(),
                    why: None,
                })
                .collect(),
            waiting: state
                .queue
                .waiting()
                .iter()
                .map(|one| Turn {
                    ticket: one.ticket,
                    label: label(one.ticket),
                    cpus: one.cpus,
                    memory_bytes: one.memory,
                    memory_used_bytes: None,
                    for_s: now.saturating_sub(one.since).as_secs_f64(),
                    why: Some(one.why.clone()),
                })
                .collect(),
            services,
            totals: state.totals,
        }
    }
}
