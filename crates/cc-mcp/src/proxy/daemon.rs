//! The program that keeps the servers.

use super::upstream::{self, Happens, Out, Talk, is_modern};
use super::{Config, Hello, Identity, ServerStatus, Status, VERSION, Want, Welcome, private_folder, variables};
use crate::process::{LARGEST, read_line};
use crate::queue;
use crate::rpc::{Failure, Kind, Message, code, field};
use anyhow::{Context, Result, bail};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Notify, oneshot};

/// How many shims can be connected.
const MOST_SESSIONS: u64 = 1024;

/// What a daemon needs to know.
#[derive(Debug, Clone)]
pub struct Settings {
    /// Where it listens.
    pub socket: PathBuf,
    /// Which servers it may start. It is read again for each session.
    pub config: PathBuf,
    /// It ends when nobody has been there and it has had no server for this long. Nothing: only when somebody says so.
    pub idle: Option<Duration>,
}

type Key = (Identity, Talk);

struct Daemon {
    settings: Settings,
    upstreams: Mutex<HashMap<Key, queue::Sender<Happens>>>,
    sessions: AtomicU64,
    next: AtomicU64,
    stop: Notify,
}

/// Listens until somebody stops it. If there is another one on that socket, that is an error.
pub async fn run(settings: Settings) -> Result<()> {
    let socket = settings.socket.clone();
    let folder = socket.parent().context("the socket is in no folder")?;
    private_folder(folder)?;
    // Whoever has this is the daemon. A socket that is there says nothing: whoever dies leaves it.
    let lock = std::fs::File::options().create(true).append(true).open(socket.with_extension("lock"))?;
    match rustix::fs::flock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => {}
        Err(rustix::io::Errno::WOULDBLOCK) => bail!("there is a daemon already"),
        Err(problem) => return Err(problem).context("the lock of the daemon"),
    }
    match std::fs::remove_file(&socket) {
        Err(problem) if problem.kind() != std::io::ErrorKind::NotFound => {
            return Err(problem).with_context(|| socket.display().to_string());
        }
        _ => {}
    }
    let listener = UnixListener::bind(&socket).with_context(|| socket.display().to_string())?;
    let daemon = Arc::new(Daemon {
        settings,
        upstreams: Mutex::default(),
        sessions: AtomicU64::new(0),
        next: AtomicU64::new(1),
        stop: Notify::new(),
    });
    // One that comes while we do something else waits here.
    let mut interrupt = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let Ok((stream, _)) = accepted else {
                    // There are too many files open. Somebody will close one.
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                };
                let daemon = daemon.clone();
                tokio::spawn(async move { daemon.session(stream).await });
            }
            _ = interrupt.recv() => break,
            _ = terminate.recv() => break,
            () = daemon.stop.notified() => break,
            () = daemon.nobody() => break,
        }
    }
    // Nobody new from here on: a shim that comes now starts another daemon, that waits for the lock.
    let _ = std::fs::remove_file(&socket);
    drop(listener);
    daemon.end().await;
    drop(lock);
    Ok(())
}

impl Daemon {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<Key, queue::Sender<Happens>>> {
        self.upstreams.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Comes back when there has been nobody for as long as somebody said.
    async fn nobody(&self) {
        let Some(idle) = self.settings.idle else { return std::future::pending().await };
        loop {
            let before = self.next.load(Ordering::Relaxed);
            tokio::time::sleep(idle).await;
            let same = before == self.next.load(Ordering::Relaxed);
            if same && self.sessions.load(Ordering::Relaxed) == 0 && self.lock().is_empty() {
                return;
            }
        }
    }

    /// Stops every server, all at once.
    async fn end(&self) {
        let all: Vec<_> = self.lock().drain().map(|(_, one)| one).collect();
        let mut done = Vec::new();
        for one in all {
            let (tell, wait) = oneshot::channel();
            if one.send(Happens::Stop(tell)).await.is_ok() {
                done.push(wait);
            }
        }
        for one in done {
            let _ = tokio::time::timeout(Duration::from_secs(10), one).await;
        }
    }

    async fn session(self: Arc<Self>, stream: UnixStream) {
        // The folder is only ours already. This is for whoever got in before it was.
        let us = rustix::process::getuid().as_raw();
        if stream.peer_cred().map(|who| who.uid()).ok() != Some(us) {
            return;
        }
        if self.sessions.fetch_add(1, Ordering::Relaxed) < MOST_SESSIONS {
            // How a session ends is for its client, and it knows.
            let _ = self.clone().talk(stream).await;
        }
        self.sessions.fetch_sub(1, Ordering::Relaxed);
    }

    async fn talk(self: Arc<Self>, stream: UnixStream) -> Result<()> {
        let (read, mut write) = stream.into_split();
        let mut read = BufReader::new(read);
        let first = tokio::time::timeout(Duration::from_secs(10), read_line(&mut read, LARGEST)).await??;
        let hello: Hello = serde_json::from_slice(&first.context("it said nothing")?)?;
        let identity = self.welcome(&hello);
        let no = identity.as_ref().err().map(|problem| format!("{problem:#}"));
        let mut line = serde_json::to_vec(&Welcome { no })?;
        line.push(b'\n');
        write.write_all(&line).await?;
        let (identity, config) = match (identity?, hello.want) {
            (Some(both), _) => both,
            (None, Want::Status) => {
                let mut line = serde_json::to_vec(&self.status().await)?;
                line.push(b'\n');
                return Ok(write.write_all(&line).await?);
            }
            (None, _) => {
                self.stop.notify_one();
                return Ok(());
            }
        };
        let session = self.next.fetch_add(1, Ordering::Relaxed);
        let (lines_out, mut lines) = queue::channel::<Vec<u8>>(1024);
        let out = Out { lines: lines_out, hang_up: Arc::default() };
        let ended_first = out.clone();
        let writer = tokio::spawn(async move {
            while let Some(line) = lines.recv().await {
                if write.write_all(&line).await.is_err() {
                    break;
                }
            }
        });
        let mut one = Session { daemon: &self, number: session, identity, config, out, modern: None, legacy: None };
        let ended = tokio::select! {
            ended = one.listen(&mut read) => ended,
            // It does not read, or cannot any more.
            () = ended_first.hang_up.notified() => Ok(()),
            () = ended_first.lines.closed() => Ok(()),
        };
        for upstream in [one.modern.take(), one.legacy.take()].into_iter().flatten() {
            let _ = upstream.send(Happens::Detach { session }).await;
        }
        drop(one);
        writer.abort();
        ended
    }

    /// Whether whoever comes may speak with the server that they want, and as whom. Nothing if they want no server.
    fn welcome(&self, hello: &Hello) -> Result<Option<(Identity, super::Shared)>> {
        if hello.cc_mcp != VERSION {
            bail!("this daemon speaks version {VERSION} and not {}", hello.cc_mcp);
        }
        let Want::Server { name, folder, env } = &hello.want else { return Ok(None) };
        let config = Config::read(&self.settings.config)?;
        let server = config.server(name)?;
        let folder = server.folder.as_ref().unwrap_or(folder);
        if !folder.is_absolute() {
            bail!("the folder of a server has to be a whole path");
        }
        let identity = Identity {
            server: name.clone(),
            command: server.command.clone(),
            args: server.args.clone(),
            // The settings say which ones, whatever came.
            env: variables(server, env.clone().into_iter()),
            folder: folder.clone(),
            only: server.private.then(|| self.next.fetch_add(1, Ordering::Relaxed)),
        };
        Ok(Some((identity, server.clone())))
    }

    async fn status(&self) -> Status {
        let all: Vec<_> = self.lock().values().cloned().collect();
        let mut servers: Vec<ServerStatus> = Vec::new();
        for one in all {
            let (tell, answer) = oneshot::channel();
            if one.send(Happens::Status(tell)).await.is_ok()
                && let Ok(status) = answer.await
            {
                servers.push(status);
            }
        }
        servers.sort_by(|a, b| (&a.server, &a.era, a.process).cmp(&(&b.server, &b.era, b.process)));
        // Whoever asks is a session too, and does not count.
        let sessions = self.sessions.load(Ordering::Relaxed).saturating_sub(1);
        Status { process: std::process::id(), sessions, servers }
    }

    /// Puts a session with the server for this identity and this conversation, that is there or is made now. Nothing if it
    /// has no room at this moment.
    ///
    /// It says that somebody is there while it has the lock. If not, the server could go between one thing and the other,
    /// and whoever came would wait for ever for one that does not listen any more.
    fn attach(
        self: &Arc<Self>,
        identity: &Identity,
        talk: Talk,
        config: &super::Shared,
        (session, out): (u64, &Out),
    ) -> Option<queue::Sender<Happens>> {
        let mut all = self.lock();
        let key = (identity.clone(), talk);
        let attach = Happens::Attach { session, out: out.clone() };
        if let Some(one) = all.get(&key).filter(|one| !one.is_closed()) {
            return one.try_send(attach).is_ok().then(|| one.clone());
        }
        let (daemon, whose) = (Arc::downgrade(self), key.clone());
        let gone = move |happens: &queue::Receiver<Happens>| {
            let Some(daemon) = daemon.upgrade() else { return true };
            // With this lock nobody can find it, so nothing comes between looking and going.
            let mut all = daemon.lock();
            let may = happens.is_empty();
            if may {
                all.remove(&whose);
            }
            may
        };
        let one = upstream::spawn(key.0.clone(), key.1.clone(), config.clone(), gone);
        all.insert(key, one.clone());
        one.try_send(attach).is_ok().then_some(one)
    }
}

/// One shim that is connected.
struct Session<'a> {
    daemon: &'a Arc<Daemon>,
    number: u64,
    identity: Identity,
    config: super::Shared,
    out: Out,
    /// The servers that it speaks with: a client can ask in the new age first, and then begin in the old one.
    modern: Option<queue::Sender<Happens>>,
    legacy: Option<queue::Sender<Happens>>,
}

impl Session<'_> {
    async fn listen(&mut self, read: &mut (impl tokio::io::AsyncBufRead + Unpin)) -> Result<()> {
        while let Some(line) = read_line(read, LARGEST).await? {
            if line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let Ok(messages) = Message::read(&line) else {
                self.refuse(None, Failure::new(code::PARSE, "that is no message")).await;
                continue;
            };
            for message in messages {
                self.one(message).await;
            }
        }
        Ok(())
    }

    async fn refuse(&self, id: Option<crate::rpc::Id>, failure: Failure) {
        let _ = self.out.lines.send(Message::refusal(id, failure).line()).await;
    }

    async fn one(&mut self, message: Message) {
        let begins = message.method.as_deref() == Some("initialize");
        // What says nothing about its age is of the conversation that there is.
        let modern = is_modern(&message)
            || (!begins && self.legacy.is_none() && !matches!(message.kind(), Some(Kind::Request(_))));
        if begins && self.legacy.is_none() {
            let version = field(message.params.as_ref(), "protocolVersion").unwrap_or_default();
            // If it is only for this client, it hears what the client says that it can do.
            let params = message.params.as_ref().filter(|_| self.identity.only.is_some());
            let talk = Talk::Legacy { version, params: params.map(|params| params.get().to_owned()) };
            self.legacy = Some(self.attach(talk).await);
        }
        if modern && self.modern.is_none() && message.id.is_some() {
            self.modern = Some(self.attach(Talk::Modern).await);
        }
        let to = if modern { &self.modern } else { &self.legacy };
        let Some(to) = to else {
            if let Some(Kind::Request(id)) = message.kind() {
                let failure = Failure::new(code::INVALID_REQUEST, "nobody has said `initialize`");
                self.refuse(Some(id), failure).await;
            }
            return;
        };
        let id = message.id.clone();
        let says = Happens::Says { session: self.number, message: Box::new(message) };
        if to.send(says).await.is_err() {
            self.refuse(id, Failure::new(code::SERVER_DOWN, "the daemon is ending")).await;
        }
    }

    async fn attach(&self, talk: Talk) -> queue::Sender<Happens> {
        loop {
            let us = (self.number, &self.out);
            if let Some(upstream) = self.daemon.attach(&self.identity, talk.clone(), &self.config, us) {
                return upstream;
            }
            // It has more to do than it can remember.
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }
}

/// Whether somebody listens there.
pub fn is_there(socket: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(socket).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn whoever_came_is_seen_before_the_server_goes() {
        let settings = Settings { socket: "/s".into(), config: "/c".into(), idle: None };
        let daemon = Arc::new(Daemon {
            settings,
            upstreams: Mutex::default(),
            sessions: AtomicU64::new(0),
            next: AtomicU64::new(1),
            stop: Notify::new(),
        });
        // It goes as soon as nobody is there.
        let config: Config = toml::from_str("[servers.a]\ncommand = '/no/such'\nidle_seconds = 0\n").unwrap();
        let config = config.server("a").unwrap();
        for session in 0..200 {
            let identity = Identity {
                server: "a".into(),
                command: "/no/such".into(),
                args: vec![session.to_string()],
                env: Default::default(),
                folder: "/".into(),
                only: None,
            };
            let (lines, _heard) = queue::channel(1);
            let out = Out { lines, hang_up: Arc::default() };
            let one = daemon.attach(&identity, Talk::Modern, config, (session, &out)).unwrap();
            let (tell, answer) = oneshot::channel();
            one.send(Happens::Status(tell)).await.unwrap();
            assert_eq!(answer.await.unwrap().sessions, 1);
        }
    }
}
