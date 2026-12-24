//! Starts a program with everything around it that tells what it does.
//!
//! The program is what it would be without us: the same arguments, the same input, the same output, and its end is the
//! one that it has. What it gets from us are variables.

use crate::otlp::receiver::Received;
use crate::otlp::{self, Receiver};
use crate::recorder::Recorder;
use crate::setup;
use crate::stream::{Parser, Seen, Time};
use crate::watch::Watcher;
use anyhow::Context as _;
use lab_core::event::{Body, Event, Source, Span};
use lab_core::private::{Sealer, hex};
use lab_core::{Clock, Stamp, SystemClock};
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process, kill_process_group, waitid};
use std::ffi::OsString;
use std::io::Read as _;
use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::process::{Child, ChildStdout, Command};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::{Instant, sleep_until, timeout};

/// The longest line of a stream that we read. A longer one goes through, and is not in the events.
const LONGEST_LINE: usize = 64 << 20;
/// How long a program that was told to end may take, for each of the two ways of telling it that it can answer to.
const GRACE: Duration = Duration::from_secs(10);
/// How long we wait for what is still on its way when the program has ended.
const REST: Duration = Duration::from_secs(5);

/// What the program reads.
#[derive(Debug, Clone)]
pub enum Input {
    /// Nothing.
    Nothing,
    /// What we would.
    Ours,
    /// These bytes, and then nothing.
    Bytes(Vec<u8>),
    /// What somebody says while it runs, until they have nothing more to say.
    Fed(Feed),
}

/// The end of the program's input that we have. See [`Input::fed`].
#[derive(Debug, Clone)]
pub struct Feed(Arc<Mutex<Option<UnboundedReceiver<Vec<u8>>>>>);

impl Input {
    /// An input to talk with the program while it runs. Without the sender, the input ends. Only the first program that
    /// gets it hears it.
    pub fn fed() -> (UnboundedSender<Vec<u8>>, Self) {
        let (say, hear) = unbounded_channel();
        (say, Self::Fed(Feed(Arc::new(Mutex::new(Some(hear))))))
    }
}

/// Where what the program prints goes.
#[derive(Debug, Clone)]
pub enum Output {
    /// Where ours does.
    Ours,
    /// Nowhere.
    Nowhere,
    /// To this file. If it is there, what it had goes.
    File(PathBuf),
}

/// A program to start, and what to look at meanwhile.
#[derive(Debug, Clone)]
pub struct Launch {
    /// The program.
    pub program: OsString,
    /// Its arguments.
    pub arguments: Vec<OsString>,
    /// Where it runs. Nothing is where we do.
    pub folder: Option<PathBuf>,
    /// Whether it gets none of our variables.
    pub clean: bool,
    /// Variables that it gets, or that it does not get. They are the last ones that count, also over ours.
    pub variables: Vec<(OsString, Option<OsString>)>,
    /// What it reads.
    pub input: Input,
    /// Whether it gets a task when it begins, in its arguments or in what it reads. Then t0 is written down:
    /// [`Body::PromptSent`].
    pub has_task: bool,
    /// Where what it prints goes.
    pub stdout: Output,
    /// Where what it prints for whoever watches goes.
    pub stderr: Output,
    /// Whether what it prints is the stream of JSON of Claude Code, and has to be read.
    pub stream: bool,
    /// Whether to get its telemetry.
    pub telemetry: bool,
    /// Another receiver that gets the telemetry too, without what is private.
    pub forward: Option<reqwest::Url>,
    /// How often to look at the program and all that it starts.
    pub look_at_program: Option<Duration>,
    /// How often to look at the whole machine.
    pub look_at_machine: Option<Duration>,
    /// What the program is for us in the samples. `lab-trace` looks for `claude`.
    pub label: String,
    /// The file with the key that seals what is private. Without it there are sizes and no fingerprints.
    pub key: Option<PathBuf>,
    /// How long it may take.
    pub limit: Option<Duration>,
    /// Whether it gets a group of processes of its own, which is ended whole when the program ends. Not for a program
    /// that talks with a person, because then the terminal would not listen to it.
    pub own_group: bool,
}

impl Launch {
    /// This program with everything around it that does not touch how it talks with whoever started it.
    pub fn new(program: impl Into<OsString>, arguments: impl IntoIterator<Item = impl Into<OsString>>) -> Self {
        Self {
            program: program.into(),
            arguments: arguments.into_iter().map(Into::into).collect(),
            folder: None,
            clean: false,
            variables: Vec::new(),
            input: Input::Ours,
            has_task: false,
            stdout: Output::Ours,
            stderr: Output::Ours,
            stream: false,
            telemetry: true,
            forward: None,
            look_at_program: Some(Duration::from_millis(250)),
            look_at_machine: Some(Duration::from_secs(1)),
            label: "claude".to_owned(),
            key: None,
            limit: None,
            own_group: false,
        }
    }

    /// Gives it a variable.
    pub fn variable(mut self, name: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.variables.push((name.into(), Some(value.into())));
        self
    }
}

/// Why we ended a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// It took longer than it could.
    TooLong,
    /// Somebody wanted it.
    Asked,
}

/// What happened.
#[derive(Debug, Clone, PartialEq)]
pub struct Finished {
    /// Just before it was started.
    pub started: Stamp,
    /// t0: when it got its task. If that is in the arguments, that is when it was started, and if it is in what it
    /// reads, when we gave it that.
    pub prompted: Stamp,
    /// When it had ended.
    pub ended: Stamp,
    /// What it ended with. Nothing if a signal ended it.
    pub exit_code: Option<i32>,
    /// The signal that ended it.
    pub signal: Option<i32>,
    /// Whether we ended it.
    pub stopped: Option<Stopped>,
    /// What was in its stream, if it was read.
    pub stream: Option<Seen>,
    /// What came to our receiver, if there was one.
    pub telemetry: Option<Received>,
}

impl Finished {
    /// What a shell would say that it ended with.
    pub fn code(&self) -> i32 {
        self.exit_code.or(self.signal.map(|signal| 128 + signal)).unwrap_or(1)
    }

    /// When Claude Code first said that it had finished, in its stream.
    pub fn first_delivery(&self) -> Option<Stamp> {
        self.stream.as_ref()?.turns.iter().find(|turn| !turn.notification).map(|turn| turn.at)
    }
}

/// Starts it, waits for it, and leaves in the recorder what everybody said meanwhile. When `stop` ends, the program is
/// told to end too: first as with Ctrl-C, then with `SIGTERM`, and at last with `SIGKILL`.
pub async fn launch(what: Launch, recorder: Arc<Recorder>, stop: impl Future<Output = ()>) -> anyhow::Result<Finished> {
    let sealer = what.key.as_deref().map(Sealer::open).transpose()?;
    let receiver = if what.telemetry {
        let options = otlp::Options { forward: what.forward.clone(), ..Default::default() };
        Some(Receiver::start(recorder.clone(), &options).await?)
    } else {
        None
    };
    let trace = Trace::fresh()?;
    let mut command = prepare(&what, &recorder, receiver.as_ref(), &trace)?;

    let started = SystemClock.now();
    let mut child = command.spawn().with_context(|| what.program.to_string_lossy().into_owned())?;
    let pid = child.id().and_then(|pid| Pid::from_raw(i32::try_from(pid).ok()?)).context("it has no number")?;
    let folder = what.folder.clone().unwrap_or_else(|| PathBuf::from("."));
    let watcher = Watcher::start(
        recorder.clone(),
        what.look_at_program.map(|every| (every, what.label.clone(), pid.as_raw_nonzero().get().unsigned_abs())),
        what.look_at_machine.map(|every| (every, folder)),
    );
    let prompted = if matches!(what.input, Input::Bytes(_)) { SystemClock.now() } else { started };
    if what.has_task {
        recorder.record(Event::new(prompted, Source::Harness, Body::PromptSent))?;
    }
    let feeder = feed(&mut child, what.input);
    let reader = match child.stdout.take() {
        Some(out) => {
            let sink = open(&what.stdout)?;
            Some(tokio::spawn(read(out, sink, Parser::new(Time::Live, sealer), recorder.clone())))
        }
        None => None,
    };

    let limit = what.limit.map(|limit| Instant::now() + limit);
    let stopped = wait(pid, what.own_group, limit, stop).await?;
    let ended = SystemClock.now();
    // It has ended and nobody has taken note of it, so its number is still its own.
    watcher.stop().await;
    if what.own_group {
        let _ = kill_process_group(pid, Signal::KILL);
    }
    let status = child.wait().await?;
    feeder.abort();

    let mut stream = None;
    if let Some(mut reader) = reader {
        // What it started may still have its output, and nobody waits for that for ever.
        match timeout(REST, &mut reader).await {
            Ok(parser) => stream = Some(parser?),
            Err(_) => {
                reader.abort();
                let text = "what the program started has not closed its output, so the end of the stream is missing";
                recorder.record(note(text))?;
            }
        }
    }
    let telemetry = match receiver {
        Some(receiver) => Some(receiver.stop(REST).await),
        None => None,
    };
    if stream.as_ref().is_some_and(|seen: &Seen| seen.lines > 0 && !seen.pieces) {
        let text = "the stream has no pieces (--include-partial-messages), so it does not say when requests begin";
        recorder.record(note(text))?;
    }
    recorder.record(trace.span(started, ended, !status.success()))?;
    let (exit_code, signal) = (status.code(), status.signal());
    Ok(Finished { started, prompted, ended, exit_code, signal, stopped, stream, telemetry })
}

fn note(text: &str) -> Event {
    Event::new(SystemClock.now(), Source::Harness, Body::Note { text: text.to_owned() })
}

fn prepare(what: &Launch, recorder: &Recorder, receiver: Option<&Receiver>, trace: &Trace) -> anyhow::Result<Command> {
    let mut command = Command::new(&what.program);
    command.args(&what.arguments).kill_on_drop(true);
    if let Some(folder) = &what.folder {
        command.current_dir(folder);
    }
    if what.clean {
        command.env_clear();
    }
    if let Some(receiver) = receiver {
        command.envs(setup::telemetry(&receiver.url()));
        // One of these for a single signal would win over ours.
        for signal in ["TRACES", "LOGS", "METRICS"] {
            command.env_remove(format!("OTEL_EXPORTER_OTLP_{signal}_ENDPOINT"));
            command.env_remove(format!("OTEL_EXPORTER_OTLP_{signal}_PROTOCOL"));
        }
        command.env("TRACEPARENT", trace.parent());
    }
    command.env(setup::EVENTS, std::path::absolute(recorder.path())?);
    if let Some(run) = recorder.run_id() {
        command.env(setup::RUN, run.as_str());
    }
    if let Some(host) = recorder.host_id() {
        command.env(setup::HOST, host.as_str());
    }
    if let Some(key) = &what.key {
        command.env(setup::KEY, std::path::absolute(key)?);
    }
    for (name, value) in &what.variables {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    command.stdin(match what.input {
        Input::Nothing => Stdio::null(),
        Input::Ours => Stdio::inherit(),
        Input::Bytes(_) | Input::Fed(_) => Stdio::piped(),
    });
    command.stdout(if what.stream { Stdio::piped() } else { plain(&what.stdout)? });
    command.stderr(plain(&what.stderr)?);
    if what.own_group {
        command.process_group(0);
    }
    #[cfg(target_os = "linux")]
    // SAFETY: between the fork and the program it makes one call to the system, and does not ask for memory.
    unsafe {
        command.pre_exec(|| {
            rustix::process::set_parent_process_death_signal(Some(Signal::KILL)).map_err(std::io::Error::from)
        });
    }
    Ok(command)
}

fn plain(output: &Output) -> anyhow::Result<Stdio> {
    Ok(match output {
        Output::Ours => Stdio::inherit(),
        Output::Nowhere => Stdio::null(),
        Output::File(path) => private(path)?.into(),
    })
}

/// What a program prints has what somebody asked and what they were answered, so it is only for its owner.
fn private(path: &Path) -> anyhow::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let mut options = std::fs::OpenOptions::new();
    let file = options.write(true).create(true).truncate(true).mode(0o600).open(path);
    file.with_context(|| path.display().to_string())
}

type Sink = Box<dyn AsyncWrite + Send + Unpin>;

fn open(output: &Output) -> anyhow::Result<Sink> {
    Ok(match output {
        Output::Ours => Box::new(tokio::io::stdout()),
        Output::Nowhere => Box::new(tokio::io::sink()),
        Output::File(path) => Box::new(tokio::fs::File::from_std(private(path)?)),
    })
}

/// Gives the program what it has to read. It may not read all of it, or end before.
fn feed(child: &mut Child, input: Input) -> tokio::task::JoinHandle<()> {
    let stdin = child.stdin.take();
    tokio::spawn(async move {
        let Some(mut stdin) = stdin else { return };
        match input {
            Input::Bytes(bytes) => _ = stdin.write_all(&bytes).await,
            Input::Fed(Feed(hear)) => {
                let hear = hear.lock().unwrap_or_else(PoisonError::into_inner).take();
                let Some(mut hear) = hear else { return };
                while let Some(bytes) = hear.recv().await {
                    if stdin.write_all(&bytes).await.is_err() || stdin.flush().await.is_err() {
                        return;
                    }
                }
            }
            Input::Nothing | Input::Ours => {}
        }
    })
}

/// Waits until it has ended, without taking note of it, so that its number stays its own. Tells it to end if it has to.
async fn wait(
    pid: Pid,
    own_group: bool,
    limit: Option<Instant>,
    stop: impl Future<Output = ()>,
) -> anyhow::Result<Option<Stopped>> {
    let mut ended = tokio::task::spawn_blocking(move || {
        loop {
            match waitid(WaitId::Pid(pid), WaitIdOptions::EXITED | WaitIdOptions::NOWAIT) {
                Err(rustix::io::Errno::INTR) => {}
                other => return other.map(|_| ()),
            }
        }
    });
    let tell = |signal: Signal| {
        let _ = if own_group { kill_process_group(pid, signal) } else { kill_process(pid, signal) };
    };
    let far = Instant::now() + Duration::from_secs(86_400 * 365);
    let mut stop = std::pin::pin!(stop);
    let mut stopped = None;
    let mut told = [Signal::TERM, Signal::KILL].into_iter();
    let mut next = far;
    loop {
        tokio::select! {
            // If both are true, it ended by itself.
            biased;
            done = &mut ended => {
                done??;
                return Ok(stopped);
            }
            () = &mut stop, if stopped.is_none() => {
                stopped = Some(Stopped::Asked);
                tell(Signal::INT);
                next = Instant::now() + GRACE;
            }
            () = sleep_until(limit.unwrap_or(far)), if stopped.is_none() => {
                stopped = Some(Stopped::TooLong);
                tell(Signal::INT);
                next = Instant::now() + GRACE;
            }
            () = sleep_until(next), if stopped.is_some() => {
                told.next().into_iter().for_each(tell);
                next = Instant::now() + GRACE;
            }
        }
    }
}

/// Lets what the program prints go through, untouched and at once, and reads it on the way.
async fn read(mut from: ChildStdout, mut to: Sink, mut parser: Parser, recorder: Arc<Recorder>) -> Seen {
    let mut buffer = vec![0; 1 << 16];
    let mut line = Vec::new();
    let mut too_long = false;
    let write = |events: Vec<Event>| {
        if let Err(problem) = recorder.record_all(events) {
            eprintln!("cc-profiler: events are lost: {problem}");
        }
    };
    loop {
        let read = match from.read(&mut buffer).await {
            Ok(0) | Err(_) => break,
            Ok(read) => read,
        };
        let heard = SystemClock.now();
        if to.write_all(&buffer[..read]).await.is_err() || to.flush().await.is_err() {
            // Nobody reads us any more. The program has to notice it as if we were not here.
            break;
        }
        let mut rest = &buffer[..read];
        while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
            line.extend_from_slice(&rest[..end]);
            rest = &rest[end + 1..];
            if !std::mem::take(&mut too_long) {
                write(parser.line(&line, heard));
            }
            line.clear();
        }
        if line.len() + rest.len() > LONGEST_LINE {
            too_long = true;
            line.clear();
        }
        if !too_long {
            line.extend_from_slice(rest);
        }
    }
    drop(from);
    if !too_long {
        write(parser.line(&line, SystemClock.now()));
    }
    write(parser.finish());
    parser.seen().clone()
}

/// The trace in which everything of a run is.
#[derive(Debug)]
struct Trace {
    trace_id: String,
    span_id: String,
}

impl Trace {
    fn fresh() -> anyhow::Result<Self> {
        let mut random = [0; 24];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
        Ok(Self { trace_id: hex(&random[..16]), span_id: hex(&random[16..]) })
    }

    /// As it goes in `TRACEPARENT` (W3C Trace Context), and wanted by whoever chooses which ones to keep.
    fn parent(&self) -> String {
        format!("00-{}-{}-01", self.trace_id, self.span_id)
    }

    /// The span that has all the others inside.
    fn span(&self, started: Stamp, ended: Stamp, failed: bool) -> Event {
        let span = Span {
            name: "cc-profiler.run".to_owned(),
            trace_id: self.trace_id.clone(),
            span_id: self.span_id.clone(),
            parent_span_id: None,
            duration_ns: u64::try_from(ended.since(started).as_nanos()).unwrap_or(u64::MAX),
            failed,
            attributes: Default::default(),
        };
        Event::new(started, Source::Harness, Body::Span(span))
    }
}
