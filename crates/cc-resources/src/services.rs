//! Services that several share: an MCP server, an index, a collector of telemetry.
//!
//! Whoever needs one says its name and how to start it. The first one starts it, the others find it there, and when the
//! last one goes it is ended. While somebody uses it we look at whether it is well, and start it again if it is not, a
//! few times and more slowly each time.

use crate::protocol::Reply;
use crate::status::ServiceStatus;
use anyhow::{Context, Result, bail};
use cc_host::guard::Group;
use lab_core::lab::Lab;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::net::{SocketAddr, TcpStream};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How a service is started, and how it says that it is well.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    /// The program and its arguments.
    pub command: Vec<String>,
    /// More variables for it. The others are those of whoever started the server.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// The folder where it runs.
    #[serde(default)]
    pub folder: Option<PathBuf>,
    /// How to know that it is well. Without it, it is well while it runs.
    #[serde(default)]
    pub health: Option<Health>,
    /// How long it may take to be well for the first time, in milliseconds.
    #[serde(default = "start_ms")]
    pub start_ms: u64,
    /// How often to look, in milliseconds.
    #[serde(default = "every_ms")]
    pub every_ms: u64,
    /// How many times it may be started again in ten minutes.
    #[serde(default = "restarts")]
    pub restarts: u32,
    /// How long it stays when nobody uses it, in milliseconds.
    #[serde(default)]
    pub linger_ms: u64,
}

fn start_ms() -> u64 {
    15_000
}

fn every_ms() -> u64 {
    5_000
}

fn restarts() -> u32 {
    3
}

/// How a service says that it is well.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Health {
    /// Somebody listens at this address, such as `127.0.0.1:4318`.
    Tcp(SocketAddr),
    /// Somebody listens at this Unix socket.
    Socket(PathBuf),
    /// This command ends with 0 in five seconds.
    Command(Vec<String>),
}

impl Health {
    fn good(&self) -> bool {
        match self {
            Self::Tcp(address) => TcpStream::connect_timeout(address, Duration::from_secs(1)).is_ok(),
            Self::Socket(path) => UnixStream::connect(path).is_ok(),
            Self::Command(command) => {
                let Some((program, arguments)) = command.split_first() else { return false };
                let mut command = Command::new(program);
                command.args(arguments).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                cc_host::measure(command, Some(Duration::from_secs(5))).is_ok_and(|finished| finished.ok())
            }
        }
    }
}

impl Spec {
    /// What is wrong with it, before anybody tries.
    pub fn check(&self) -> Result<()> {
        if self.command.is_empty() {
            bail!("a service has a command");
        }
        if !(50..=3_600_000).contains(&self.every_ms) || !(1..=3_600_000).contains(&self.start_ms) {
            bail!("`every_ms` goes from 50 to 3600000, and `start_ms` from 1 to 3600000");
        }
        Ok(())
    }
}

/// The services of a lab: `services.toml`, with a table for each one.
///
/// ```toml
/// [collector]
/// command = ["otelcol", "--config", "collector.yaml"]
/// health = { tcp = "127.0.0.1:4318" }
/// ```
pub fn known(lab: &Lab) -> Result<BTreeMap<String, Spec>> {
    let path = lab.root().join("services.toml");
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let text = std::fs::read_to_string(&path).with_context(|| format!("{}", path.display()))?;
    let all: BTreeMap<String, Spec> = toml::from_str(&text).with_context(|| format!("{}", path.display()))?;
    all.iter().try_for_each(|(name, spec)| spec.check().with_context(|| format!("{}: {name}", path.display())))?;
    Ok(all)
}

/// Who uses it: the number of a connection, and where to answer it.
type Users = BTreeMap<u64, UnixStream>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Starting,
    Ready,
    Failing,
    Stopping,
}

#[derive(Debug)]
struct Service {
    spec: Spec,
    users: Users,
    /// Those that already know that it is there.
    told: BTreeSet<u64>,
    /// Since when nobody uses it.
    alone: Option<Instant>,
    phase: Phase,
    pid: Option<u32>,
    restarts: u32,
}

/// All the services, each with a thread that looks after it.
#[derive(Debug, Clone)]
pub struct Services(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    all: Mutex<State>,
    changed: Condvar,
    logs: PathBuf,
}

#[derive(Debug, Default)]
struct State {
    services: BTreeMap<String, Service>,
    /// Everything ends.
    over: bool,
}

/// What made us stop looking after a process.
enum Ended {
    /// Nobody uses it.
    Alone,
    /// It is not well, for this reason.
    Bad(String),
}

impl Services {
    /// None yet. What they print goes to a file for each one in `logs`.
    pub fn new(logs: PathBuf) -> Self {
        Self(Arc::new(Inner { all: Mutex::default(), changed: Condvar::new(), logs }))
    }

    /// Somebody needs a service. They are told on `answer` when it is there, or that it cannot be.
    pub fn hold(&self, user: u64, name: &str, spec: Spec, answer: UnixStream) -> Result<()> {
        let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
        if name.is_empty() || name.len() > 64 || name.starts_with('.') || !name.chars().all(plain) {
            bail!("the name of a service has letters, numbers, `-`, `_` and `.`, 64 at most");
        }
        spec.check()?;
        let mut state = self.lock();
        if state.over {
            bail!("the server is ending");
        }
        if let Some(service) = state.services.get_mut(name) {
            if service.spec != spec {
                bail!("somebody else uses a service `{name}` that is started in another way");
            }
            service.users.insert(user, answer);
            service.alone = None;
        } else {
            let service = Service {
                spec,
                users: BTreeMap::from([(user, answer)]),
                told: BTreeSet::new(),
                alone: None,
                phase: Phase::Starting,
                pid: None,
                restarts: 0,
            };
            state.services.insert(name.to_owned(), service);
            let (services, name) = (self.clone(), name.to_owned());
            std::thread::spawn(move || services.look_after(&name));
        }
        drop(state);
        self.0.changed.notify_all();
        Ok(())
    }

    /// Somebody does not need anything any more.
    pub fn release(&self, user: u64) {
        let mut state = self.lock();
        for service in state.services.values_mut() {
            service.told.remove(&user);
            if service.users.remove(&user).is_some() && service.users.is_empty() {
                service.alone = Some(Instant::now());
            }
        }
        drop(state);
        self.0.changed.notify_all();
    }

    /// Whether there is any.
    pub fn is_empty(&self) -> bool {
        self.lock().services.is_empty()
    }

    /// Ends all of them, and waits until they have ended.
    pub fn stop(&self) {
        let mut state = self.lock();
        state.over = true;
        self.0.changed.notify_all();
        let limit = Instant::now() + Duration::from_secs(15);
        while !state.services.is_empty() && Instant::now() < limit {
            state = self.wait(state, Duration::from_millis(100));
        }
    }

    /// How they are.
    pub fn status(&self) -> Vec<ServiceStatus> {
        let one = |(name, service): (&String, &Service)| ServiceStatus {
            name: name.clone(),
            state: match service.phase {
                Phase::Starting => "starting",
                Phase::Ready => "ready",
                Phase::Failing => "failing",
                Phase::Stopping => "stopping",
            }
            .to_owned(),
            pid: service.pid,
            users: service.users.len(),
            restarts: service.restarts,
        };
        self.lock().services.iter().map(one).collect()
    }

    /// Nobody leaves the list half done, so what somebody who panicked left is good.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.all.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, state: MutexGuard<'a, State>, time: Duration) -> MutexGuard<'a, State> {
        self.0.changed.wait_timeout(state, time).unwrap_or_else(PoisonError::into_inner).0
    }

    /// Changes something of a service, if it is still there.
    fn change(&self, name: &str, change: impl FnOnce(&mut Service)) {
        if let Some(service) = self.lock().services.get_mut(name) {
            change(service);
        }
    }

    /// Whether nobody has used it for as long as it stays without anybody.
    fn is_alone(state: &State, name: &str) -> bool {
        let Some(service) = state.services.get(name) else { return true };
        let linger = Duration::from_millis(service.spec.linger_ms);
        state.over || service.alone.is_some_and(|since| since.elapsed() >= linger)
    }

    /// The life of a service, in a thread of its own.
    fn look_after(&self, name: &str) {
        let Some(spec) = self.lock().services.get(name).map(|service| service.spec.clone()) else { return };
        let mut starts: Vec<Instant> = Vec::new();
        loop {
            {
                // Whether to go on and to leave the list is decided at once, so nobody can come in between.
                let mut state = self.lock();
                if Self::is_alone(&state, name) {
                    state.services.remove(name);
                    drop(state);
                    self.0.changed.notify_all();
                    return;
                }
            }
            starts.retain(|start| start.elapsed() < Duration::from_secs(600));
            starts.push(Instant::now());
            self.change(name, |service| service.phase = Phase::Starting);
            let ended = match self.start(name, &spec) {
                Ok((mut child, group)) => {
                    self.change(name, |service| service.pid = Some(child.id()));
                    let ended = self.watch(name, &spec, &mut child);
                    self.change(name, |service| {
                        service.phase = if matches!(ended, Ended::Alone) { Phase::Stopping } else { Phase::Failing };
                    });
                    end(&mut child, &group);
                    self.change(name, |service| service.pid = None);
                    ended
                }
                Err(problem) => Ended::Bad(format!("{problem:#}")),
            };
            let Ended::Bad(why) = ended else { continue };
            eprintln!("service {name}: {why}");
            if starts.len() > spec.restarts as usize {
                self.give_up(name, &why);
                return;
            }
            // A little more each time: 100 ms, 200 ms, 400 ms…
            let pause = Duration::from_millis(100 << (starts.len() - 1).min(8));
            self.change(name, |service| service.restarts += 1);
            self.rest(name, pause);
        }
    }

    /// Tells everybody that it cannot be, and forgets it, so that the next one can try again.
    fn give_up(&self, name: &str, why: &str) {
        let Some(service) = self.lock().services.remove(name) else { return };
        let problem = format!(
            "service {name}: {why}. Started {} times. Its log: {}",
            service.restarts + 1,
            self.log(name).display()
        );
        for answer in service.users.values() {
            // Whoever does not read this has gone.
            let _ = crate::protocol::write(answer, &Reply::Refused { problem: problem.clone() });
            let _ = answer.shutdown(std::net::Shutdown::Both);
        }
        self.0.changed.notify_all();
    }

    fn log(&self, name: &str) -> PathBuf {
        self.0.logs.join(format!("{name}.log"))
    }

    fn start(&self, name: &str, spec: &Spec) -> Result<(Child, Group)> {
        let log = open_log(&self.log(name))?;
        let mut command = Command::new(&spec.command[0]);
        command.args(&spec.command[1..]).envs(&spec.env).process_group(0);
        command.stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
        if let Some(folder) = &spec.folder {
            command.current_dir(folder);
        }
        #[cfg(target_os = "linux")]
        // SAFETY: between the fork and the program it makes one call to the system, and does not ask for memory. It is
        // told when the thread that starts it ends, and that is the one that looks after it until it has ended.
        unsafe {
            command.pre_exec(|| match libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) {
                0 => Ok(()),
                _ => Err(std::io::Error::last_os_error()),
            });
        }
        let mut child = command.spawn().with_context(|| spec.command[0].clone())?;
        match Group::enter(child.id()) {
            Ok(group) => Ok((child, group)),
            Err(problem) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(problem.into())
            }
        }
    }

    /// Looks at it until nobody uses it or it is not well.
    fn watch(&self, name: &str, spec: &Spec, child: &mut Child) -> Ended {
        let began = Instant::now();
        let (mut ready, mut bad) = (false, 0);
        loop {
            if Self::is_alone(&self.lock(), name) {
                return Ended::Alone;
            }
            if let Some(how) = ended(child) {
                return Ended::Bad(how);
            }
            // Without anything to ask, running for a moment is all that there is to see.
            let good = match &spec.health {
                Some(health) => health.good(),
                None => began.elapsed() >= Duration::from_millis(100),
            };
            if good {
                (ready, bad) = (true, 0);
                self.tell(name, child.id());
            } else if ready {
                bad += 1;
                if bad >= 3 {
                    return Ended::Bad("it has not answered three times".to_owned());
                }
            } else if began.elapsed() >= Duration::from_millis(spec.start_ms) {
                return Ended::Bad(format!("it was not ready in {} ms", spec.start_ms));
            }
            let pause = if ready { Duration::from_millis(spec.every_ms) } else { Duration::from_millis(50) };
            self.rest(name, pause);
        }
    }

    /// Tells whoever does not know it yet that it is there.
    fn tell(&self, name: &str, pid: u32) {
        self.change(name, |service| {
            service.phase = Phase::Ready;
            for (user, answer) in &service.users {
                if service.told.insert(*user) {
                    let _ = crate::protocol::write(answer, &Reply::Ready { pid });
                }
            }
        });
    }

    /// Waits, and comes back before if there is somebody new to be told, or nobody left.
    fn rest(&self, name: &str, time: Duration) {
        let limit = Instant::now() + time;
        let mut state = self.lock();
        loop {
            let left = limit.saturating_duration_since(Instant::now());
            let news = state.services.get(name).is_none_or(|service| {
                service.phase == Phase::Ready && service.users.keys().any(|user| !service.told.contains(user))
            });
            if left.is_zero() || news || Self::is_alone(&state, name) {
                return;
            }
            // Somebody who stays a while without users has to be looked at when that while is over.
            state = self.wait(state, left.min(Duration::from_millis(500)));
        }
    }
}

/// How it ended, if it has. Nobody waits for it here, so its number and that of its group are still its own.
fn ended(child: &Child) -> Option<String> {
    use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
    let pid = i32::try_from(child.id()).ok().and_then(Pid::from_raw)?;
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    match waitid(WaitId::Pid(pid), options) {
        Ok(None) | Err(rustix::io::Errno::INTR) => None,
        Ok(Some(status)) => Some(match (status.exit_status(), status.terminating_signal()) {
            (Some(code), _) => format!("it ended with {code}"),
            (None, Some(signal)) => format!("it was ended by signal {signal}"),
            (None, None) => "it ended".to_owned(),
        }),
        Err(problem) => Some(format!("nobody knows how it is: {problem}")),
    }
}

/// Asks it to end, and ends it if it does not in five seconds, with all that it has started.
fn end(child: &mut Child, group: &Group) {
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: it takes two numbers. Nobody has waited for the child yet, so the group is still its own.
        unsafe { libc::kill(-pid, libc::SIGTERM) };
    }
    let limit = Instant::now() + Duration::from_secs(5);
    while ended(child).is_none() && Instant::now() < limit {
        std::thread::sleep(Duration::from_millis(10));
    }
    group.kill();
    let _ = child.wait();
}

/// The log of a service, only for its owner. When it has more than 16 MiB it begins again, and the old one stays once.
fn open_log(path: &Path) -> Result<std::fs::File> {
    let failed = || format!("{}", path.display());
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).with_context(failed)?;
    }
    if std::fs::metadata(path).is_ok_and(|log| log.len() > 16 << 20) {
        std::fs::rename(path, path.with_extension("old.log")).with_context(failed)?;
    }
    OpenOptions::new().create(true).append(true).mode(0o600).open(path).with_context(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_services() {
        let folder = tempfile::tempdir().unwrap();
        let lab = Lab::open(folder.path()).unwrap();
        assert!(known(&lab).unwrap().is_empty());
        let path = folder.path().join("services.toml");
        std::fs::write(&path, "[a]\ncommand = [\"x\"]\nhealth = { tcp = \"127.0.0.1:1\" }\n").unwrap();
        let all = known(&lab).unwrap();
        assert_eq!(all["a"].health, Some(Health::Tcp("127.0.0.1:1".parse().unwrap())));
        assert_eq!(all["a"].restarts, 3);
        std::fs::write(&path, "[a]\ncommand = []\n").unwrap();
        assert!(known(&lab).is_err());
        std::fs::write(&path, "[a]\ncomand = [\"x\"]\n").unwrap();
        assert!(format!("{:#}", known(&lab).unwrap_err()).contains("comand"));
    }
}
