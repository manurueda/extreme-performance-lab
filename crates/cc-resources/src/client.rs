//! Asking for a turn, or for a service.

use crate::folder;
use crate::protocol::{self, Reply, Request};
use crate::services::Spec;
use crate::status::Status;
use anyhow::{Context, Result, bail};
use lab_core::lab::Lab;
use lab_core::socket::unless_gone;
use std::io::{self, BufReader, ErrorKind};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A command with this variable has the turn of somebody above it, and must not wait for another one: whoever has the
/// first one waits for it, and nobody would ever end.
pub const INSIDE: &str = "CC_RESOURCES_TICKET";

/// The variable with the run of the lab that a command is of, for the events.
pub const RUN: &str = "CC_LAB_RUN_ID";

/// The variable with the lab that gives the turns, if that is not the lab where everything else is. So those who may not
/// share a cache can still share one machine.
pub const TURNS: &str = "CC_RESOURCES_LAB";

/// How many servers can go when somebody calls them, one after another.
const TRIES: usize = 5;

/// What somebody asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    /// How many processors it keeps busy for sure. For Cargo it is 1, because it asks the jobserver for the others.
    pub cpus: u32,
    /// How much memory it may need.
    pub memory_bytes: u64,
    /// What it is, for people.
    pub label: String,
    /// Of which run of the lab.
    pub run: Option<String>,
    /// How long to wait. Without it, as long as it takes.
    pub patience: Option<Duration>,
}

impl Default for Ask {
    fn default() -> Self {
        Self { cpus: 1, memory_bytes: 2 << 30, label: "command".to_owned(), run: None, patience: None }
    }
}

/// A turn. It ends when this goes, and also when this program dies.
#[derive(Debug)]
pub struct Lease {
    stream: UnixStream,
    /// Its number.
    pub ticket: u64,
    /// How many processors it has for sure.
    pub cpus: u32,
    /// How long it waited.
    pub waited: Duration,
    jobserver: String,
}

impl Lease {
    /// Tells a command where the jobserver is, and that it has a turn.
    pub fn prepare(&self, command: &mut Command) {
        let flags = format!("-j --jobserver-auth=fifo:{}", self.jobserver);
        // Cargo and what it starts look at this one before the others.
        command.env("CARGO_MAKEFLAGS", &flags).env(INSIDE, self.ticket.to_string());
        if knows_fifo(Path::new(command.get_program())) {
            command.env("MAKEFLAGS", flags);
        }
    }

    /// Says which process has it, so that what it uses is not counted as free and as promised.
    pub fn started(&mut self, pid: u32) {
        // If the server has gone, the turn has no more meaning, and the command goes on.
        let _ = protocol::write(&self.stream, &Request::Started { pid });
    }

    /// Gives it back, and says how it ended.
    pub fn finish(self, exit_code: Option<i32>) {
        let _ = protocol::write(&self.stream, &Request::Finished { exit_code });
    }
}

/// Whether this is a make that can use a named pipe, which it can from 4.4 on. The one of a Mac is 3.81.
fn knows_fifo(program: &Path) -> bool {
    if !matches!(program.file_name().and_then(|name| name.to_str()), Some("make" | "gmake")) {
        return false;
    }
    let version = cc_host::environment::version(&program.to_string_lossy()).unwrap_or_default();
    let mut numbers = version.split('.').map(|n| n.parse::<u32>().unwrap_or(0));
    (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0)) >= (4, 4)
}

/// A service that is there for as long as you have this.
#[derive(Debug)]
pub struct Held {
    _stream: UnixStream,
    /// Its first process.
    pub pid: u32,
}

/// Whether to start a server when there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// No: then there is an error.
    Never,
    /// With this program.
    With(PathBuf),
}

impl Start {
    /// With `cc-resources`: this program if it is it, the one next to this program, or the one in `PATH`.
    pub fn find() -> Self {
        let ours = std::env::current_exe().ok();
        let next =
            ours.map(|ours| if ours.ends_with("cc-resources") { ours } else { ours.with_file_name("cc-resources") });
        let there = next.filter(|path| path.is_file()).or_else(|| cc_host::environment::find_program("cc-resources"));
        there.map_or(Self::Never, Self::With)
    }
}

/// Asks for a turn, and waits for it. `waits` is told why, when it has to.
pub fn lease(lab: &Lab, ask: &Ask, start: &Start, mut waits: impl FnMut(usize, &str)) -> Result<Lease> {
    let request = Request::Acquire {
        cpus: ask.cpus,
        memory_bytes: ask.memory_bytes,
        label: ask.label.clone(),
        run: ask.run.clone(),
    };
    let limit = ask.patience.map(|patience| Instant::now() + patience);
    let (stream, reply) = talk(lab, &request, start, limit, |reply| match reply {
        Reply::Queued { ahead, why, .. } => {
            waits(*ahead, why);
            true
        }
        _ => false,
    })?;
    match reply {
        Reply::Granted { ticket, cpus, waited_ms, jobserver } => {
            let waited = Duration::try_from_secs_f64(waited_ms / 1e3).unwrap_or_default();
            Ok(Lease { stream, ticket, cpus, waited, jobserver })
        }
        other => bail!("the server said something else: {other:?}"),
    }
}

/// Makes sure that a service is there, and waits until it is well.
pub fn hold(lab: &Lab, name: &str, spec: &Spec, start: &Start) -> Result<Held> {
    // The server is in another folder, and has to find the same files.
    let mut spec = spec.clone();
    let here = std::env::current_dir().context("this folder")?;
    spec.folder = Some(spec.folder.map_or(here.clone(), |folder| here.join(folder)));
    let request = Request::Hold { name: name.to_owned(), spec };
    let (stream, reply) = talk(lab, &request, start, None, |_| false)?;
    match reply {
        Reply::Ready { pid } => Ok(Held { _stream: stream, pid }),
        other => bail!("the server said something else: {other:?}"),
    }
}

/// How things are. Nothing if there is no server.
pub fn status(lab: &Lab) -> Result<Option<Status>> {
    let Some(mut stream) = connect(&lab.sockets())? else { return Ok(None) };
    match ask(&mut stream, &Request::Status, Some(Duration::from_secs(10)))? {
        Some(Reply::Status(status)) => Ok(Some(*status)),
        None => Ok(None),
        Some(other) => bail!("the server said something else: {other:?}"),
    }
}

/// Asks the server to end. Says whether there was one.
pub fn stop(lab: &Lab) -> Result<bool> {
    let Some(mut stream) = connect(&lab.sockets())? else { return Ok(false) };
    match ask(&mut stream, &Request::Stop, Some(Duration::from_secs(10)))? {
        Some(Reply::Stopping) => {}
        Some(Reply::Refused { problem }) => bail!(problem),
        None => return Ok(false),
        Some(other) => bail!("the server said something else: {other:?}"),
    }
    // Until its lock is free, so that another one can start.
    let limit = Instant::now() + Duration::from_secs(20);
    while folder::claim(&lab.sockets())?.is_none() {
        if Instant::now() > limit {
            bail!("the server said that it would end, and is still there");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(true)
}

fn ask(stream: &mut UnixStream, request: &Request, limit: Option<Duration>) -> Result<Option<Reply>> {
    unless_gone(stream.set_read_timeout(limit))?;
    protocol::write(&mut *stream, request)?;
    Ok(protocol::read(&mut BufReader::new(stream))?)
}

/// Asks for something that takes a while. `goes_on` says whether an answer is not the last one yet.
fn talk(
    lab: &Lab,
    request: &Request,
    start: &Start,
    limit: Option<Instant>,
    mut goes_on: impl FnMut(&Reply) -> bool,
) -> Result<(UnixStream, Reply)> {
    // A server that was about to end can take the call and go. Then there is another one.
    for _ in 0..TRIES {
        let stream = reach(&lab.sockets(), lab, start)?;
        if protocol::write(&stream, request).is_err() {
            continue;
        }
        let mut from = BufReader::new(stream.try_clone()?);
        loop {
            if let Some(limit) = limit {
                let left = limit.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    bail!("it was not its turn in time");
                }
                unless_gone(stream.set_read_timeout(Some(left)))?;
            }
            match protocol::read::<Reply>(&mut from) {
                Ok(Some(Reply::Refused { problem })) => bail!(problem),
                Ok(Some(reply)) if goes_on(&reply) => {}
                Ok(Some(reply)) => {
                    unless_gone(stream.set_read_timeout(None))?;
                    return Ok((stream, reply));
                }
                Ok(None) => break,
                Err(problem) if matches!(problem.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    bail!("it was not its turn in time");
                }
                Err(problem) if problem.kind() == ErrorKind::ConnectionReset => break,
                Err(problem) => return Err(problem).context("the server"),
            }
        }
    }
    bail!("the server goes away each time that somebody calls it")
}

/// The server, if there is one.
fn connect(folder: &Path) -> Result<Option<UnixStream>> {
    let gone = |problem: &io::Error| matches!(problem.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused);
    for _ in 0..TRIES {
        match UnixStream::connect(folder::socket(folder)) {
            Ok(stream) => {
                // Somebody else could have made the folder before us.
                folder::check(folder)?;
                match folder::same_user(&stream) {
                    Some(true) => return Ok(Some(stream)),
                    Some(false) => bail!("{}: another user listens there", folder.display()),
                    // It let us in and went. There can be another one now.
                    None => {}
                }
            }
            Err(problem) if gone(&problem) => return Ok(None),
            Err(problem) => return Err(problem).with_context(|| format!("{}", folder.display())),
        }
    }
    Ok(None)
}

/// The server, started if there is none.
fn reach(folder: &Path, lab: &Lab, start: &Start) -> Result<UnixStream> {
    if let Some(stream) = connect(folder)? {
        return Ok(stream);
    }
    let Start::With(program) = start else { bail!("no server is running: `cc-resources serve`") };
    let mut command = Command::new(program);
    // It leaves a server behind and ends when that one listens, so nobody has to wait for a child of ours later.
    command.arg("--lab").arg(lab.root()).args(["serve", "--background", "--idle-exit-s", "600"]);
    command.env_remove(INSIDE).stdin(Stdio::null()).stdout(Stdio::null());
    let status = command.status().with_context(|| format!("{}", program.display()))?;
    match connect(folder)? {
        Some(stream) => Ok(stream),
        None => bail!("the server did not start ({status}). Its log: {}", log(lab).display()),
    }
}

/// Where a server that nobody watches says what goes wrong.
pub fn log(lab: &Lab) -> PathBuf {
    lab.data().join("resources.log")
}

/// Starts a server that stays when we end, and waits until it listens.
pub fn start_behind(lab: &Lab, program: &Path, arguments: &[String]) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::process::CommandExt;
    let path = log(lab);
    std::fs::create_dir_all(lab.data()).with_context(|| format!("{}", lab.data().display()))?;
    let mut options = std::fs::OpenOptions::new();
    let file = options.create(true).append(true).mode(0o600).open(&path);
    let file = file.with_context(|| format!("{}", path.display()))?;
    let mut command = Command::new(program);
    command.arg("--lab").arg(lab.root()).arg("serve").args(arguments);
    // It stays for others, and starts services for them. What this session may do is not for them.
    for (name, _) in std::env::vars_os() {
        if lab_core::private::names_a_secret(&name.to_string_lossy()) {
            command.env_remove(name);
        }
    }
    // Not in our folder, that somebody may want to delete.
    command.current_dir("/").stdin(Stdio::null()).stdout(file.try_clone()?).stderr(file);
    // SAFETY: between the fork and the program it makes one call to the system, and does not ask for memory.
    unsafe {
        command.pre_exec(|| if libc::setsid() < 0 { Err(io::Error::last_os_error()) } else { Ok(()) });
    }
    let mut child = command.spawn().with_context(|| format!("{}", program.display()))?;
    let limit = Instant::now() + Duration::from_secs(10);
    loop {
        if connect(&lab.sockets())?.is_some() {
            return Ok(());
        }
        // Another one can have been faster, and then this one ends and that one listens soon.
        if let Some(status) = child.try_wait()?
            && !status.success()
        {
            bail!("the server ended with {status}. Its log: {}", path.display());
        }
        if Instant::now() > limit {
            let _ = child.kill();
            let _ = child.wait();
            bail!("the server did not listen in ten seconds. Its log: {}", path.display());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
