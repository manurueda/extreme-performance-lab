//! What Claude Code starts in place of a server: it carries lines between it and the daemon.
//!
//! It begins the daemon if there is none, and if that is not possible it becomes the server itself, so that whoever has
//! this in their settings is never worse than without it. If the daemon dies, it looks for another one and says to
//! Claude Code which requests were lost.

use super::{Config, Hello, VERSION, Want, Welcome, private_folder, variables};
use crate::process::{LARGEST, read_line};
use crate::queue;
use crate::rpc::{Failure, Id, Kind, Message, code, field};
use anyhow::{Context, Result, bail};
use std::collections::HashMap;
use std::io::ErrorKind;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};

/// How long a daemon has to be there after somebody starts it.
const PATIENCE: Duration = Duration::from_secs(5);
/// How many daemons can die in a minute before the shim gives up.
const DEATHS: usize = 5;
/// How many times in a row a daemon can hang up before it has said anything.
const TRIES: usize = 5;

/// What a shim needs to know.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The server.
    pub server: String,
    /// Where the daemon listens.
    pub socket: PathBuf,
    /// Which servers can be shared.
    pub config: PathBuf,
    /// Our own program with its arguments, to start a daemon. Nothing: only use one that is there.
    pub daemon: Option<(PathBuf, Vec<String>)>,
}

/// Runs until Claude Code or the server have had enough.
pub async fn run(settings: &Settings) -> Result<()> {
    let config = Config::read(&settings.config)?;
    let server = config.server(&settings.server)?;
    let folder = std::env::current_dir().context("where we are")?;
    let env =
        variables(server, std::env::vars_os().filter_map(|(a, b)| a.into_string().ok().zip(b.into_string().ok())));
    let want = Want::Server { name: settings.server.clone(), folder: folder.clone(), env: env.clone() };
    let connection = match connect(settings, &want).await {
        Ok(connection) => connection,
        Err(problem) => {
            // Nobody has read anything yet, so the server can have it all.
            eprintln!("cc-mcp: without a daemon, because {problem:#}");
            let mut command = std::process::Command::new(&server.command);
            command.args(&server.args).env_clear().envs(&env);
            command.current_dir(server.folder.as_ref().unwrap_or(&folder));
            return Err(command.exec()).with_context(|| format!("{} cannot be started", server.command));
        }
    };
    Shim { settings, want, open: HashMap::new(), hello: None, swallow: None }.carry(connection).await
}

type Connection = (BufReader<OwnedReadHalf>, OwnedWriteHalf);

/// Connects to the daemon, and starts one if there is none.
///
/// One that is about to end still lets somebody in, and hangs up without a word. It has done nothing then, so whoever
/// came asks again, and finds the next one.
async fn connect(settings: &Settings, want: &Want) -> Result<Connection> {
    let mut tries = 0;
    loop {
        let problem = match greet(reach(settings).await?, want).await {
            Ok(connection) => return Ok(connection),
            Err(problem) => problem,
        };
        tries += 1;
        // The last one is what a Mac answers when we ask who somebody was that has gone.
        let hung_up = problem.downcast_ref::<std::io::Error>().is_some_and(|problem| {
            matches!(
                problem.kind(),
                ErrorKind::ConnectionReset | ErrorKind::BrokenPipe | ErrorKind::UnexpectedEof | ErrorKind::NotConnected
            )
        });
        if !hung_up || tries == TRIES {
            return Err(problem);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A connection to the daemon, that nobody has said anything in.
async fn reach(settings: &Settings) -> Result<UnixStream> {
    Ok(match UnixStream::connect(&settings.socket).await {
        Ok(stream) => stream,
        Err(problem) => {
            let Some((program, args)) = &settings.daemon else { return Err(problem).context("there is no daemon") };
            private_folder(settings.socket.parent().context("the socket is in no folder")?)?;
            let mut daemon = std::process::Command::new(program);
            daemon.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            // It outlives us: that is what it is for. In a group of its own, what is for us does not reach it.
            let mut daemon = daemon.process_group(0).current_dir("/").spawn().context("the daemon")?;
            let limit = Instant::now() + PATIENCE;
            loop {
                if let Ok(stream) = UnixStream::connect(&settings.socket).await {
                    break stream;
                }
                // If this one ends, another shim can have been faster, and then its daemon will be there.
                let _ = daemon.try_wait();
                if Instant::now() > limit {
                    bail!("the daemon was not there in {} s", PATIENCE.as_secs());
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
    })
}

/// Says who we are and what we want, and hears whether we get it.
async fn greet(stream: UnixStream, want: &Want) -> Result<Connection> {
    if stream.peer_cred()?.uid() != rustix::process::getuid().as_raw() {
        bail!("the daemon is of somebody else");
    }
    let (read, mut write) = stream.into_split();
    let mut read = BufReader::new(read);
    let mut hello = serde_json::to_vec(&Hello { cc_mcp: VERSION, want: want.clone() })?;
    hello.push(b'\n');
    write.write_all(&hello).await?;
    let line = tokio::time::timeout(PATIENCE, read_line(&mut read, LARGEST)).await.context("it says nothing")??;
    let line = line.ok_or_else(|| std::io::Error::new(ErrorKind::UnexpectedEof, "it hung up"))?;
    let welcome: Welcome = serde_json::from_slice(&line).context("it says something else")?;
    match welcome.no {
        Some(no) => bail!(no),
        None => Ok((read, write)),
    }
}

struct Shim<'a> {
    settings: &'a Settings,
    want: Want,
    /// What Claude Code waits for.
    open: HashMap<Id, ()>,
    /// How it began, if it is of the old age: another daemon has to hear it too.
    hello: Option<Message>,
    /// The answer to that is not for Claude Code, that has had one already.
    swallow: Option<Id>,
}

impl Shim<'_> {
    async fn carry(mut self, connection: Connection) -> Result<()> {
        let (mut read, mut write) = connection;
        // A task of its own, because reading a line cannot be left halfway.
        let (tell, mut lines) = queue::channel(64);
        tokio::spawn(async move {
            let mut input = BufReader::new(tokio::io::stdin());
            while let Ok(Some(line)) = read_line(&mut input, LARGEST).await {
                if tell.send(line).await.is_err() {
                    return;
                }
            }
        });
        let mut output = tokio::io::stdout();
        let mut deaths: Vec<Instant> = Vec::new();
        loop {
            let (answer, mut answers) = queue::channel(64);
            let reader = tokio::spawn(async move {
                while let Ok(Some(line)) = read_line(&mut read, LARGEST).await {
                    if answer.send(line).await.is_err() {
                        return;
                    }
                }
            });
            loop {
                tokio::select! {
                    line = lines.recv() => {
                        let Some(mut line) = line else {
                            // Claude Code has gone. The daemon sees that we have too, and cancels what was ours.
                            reader.abort();
                            return Ok(());
                        };
                        self.sent(&line);
                        line.push(b'\n');
                        if write.write_all(&line).await.is_err() {
                            break;
                        }
                    }
                    line = answers.recv() => {
                        let Some(mut line) = line else { break };
                        if self.for_nobody(&line) {
                            continue;
                        }
                        line.push(b'\n');
                        output.write_all(&line).await?;
                        output.flush().await?;
                    }
                }
            }
            reader.abort();
            deaths.retain(|death| death.elapsed() < Duration::from_secs(60));
            deaths.push(Instant::now());
            // Whoever waits hears that nobody knows, and decides.
            for (id, ()) in self.open.drain() {
                let failure = Failure::new(code::SERVER_LOST, "the daemon has ended, and nobody knows what was done")
                    .with(serde_json::json!({"outcome": "unknown"}));
                output.write_all(&Message::refusal(Some(id), failure).line()).await?;
            }
            output.flush().await?;
            if deaths.len() >= DEATHS {
                bail!("{DEATHS} daemons have ended in a minute");
            }
            (read, write) = connect(self.settings, &self.want).await?;
            if let Some(hello) = &self.hello {
                self.swallow = hello.id.clone();
                // If this one has died too, whoever reads from it notices.
                let ready = Message::notification("notifications/initialized", None);
                let _ = write.write_all(&[hello.line(), ready.line()].concat()).await;
            }
        }
    }

    /// Writes down what Claude Code asks.
    fn sent(&mut self, line: &[u8]) {
        for message in Message::read(line).unwrap_or_default() {
            match message.kind() {
                Some(Kind::Request(id)) => {
                    self.open.insert(id, ());
                    if message.method.as_deref() == Some("initialize") {
                        self.hello = Some(message);
                    }
                }
                Some(Kind::Notification) if message.method.as_deref() == Some("notifications/cancelled") => {
                    if let Some(id) = field::<Id>(message.params.as_ref(), "requestId") {
                        self.open.remove(&id);
                    }
                }
                _ => {}
            }
        }
    }

    /// Writes down what was answered. True if it is not for Claude Code.
    fn for_nobody(&mut self, line: &[u8]) -> bool {
        for message in Message::read(line).unwrap_or_default() {
            if let Some(Kind::Answer(Some(id))) = message.kind() {
                if self.swallow.as_ref() == Some(&id) {
                    self.swallow = None;
                    return true;
                }
                self.open.remove(&id);
            }
        }
        false
    }
}

/// How to start a daemon with our own program.
pub fn own_daemon(lab: &Path, config: &Path) -> Option<(PathBuf, Vec<String>)> {
    let args =
        ["--lab", &lab.to_string_lossy(), "proxy", "run", "--settings", &config.to_string_lossy(), "--idle", "1800"];
    Some((std::env::current_exe().ok()?, args.iter().map(ToString::to_string).collect()))
}
