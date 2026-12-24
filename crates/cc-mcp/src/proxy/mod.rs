//! Servers that stay alive and are shared by many sessions.
//!
//! Claude Code starts one program for each server and each session, and stops it with half a second of notice. So what it
//! starts is a small [`shim`], and the servers live in a [`daemon`] of their own.
//!
//! ```text
//! Claude Code ── stdio ── shim ──┐
//! Claude Code ── stdio ── shim ──┼── socket that only you can open ── daemon ── stdio ── server
//! Claude Code ── stdio ── shim ──┘
//! ```
//!
//! Which sessions share a process is a question of [`Identity`]: the same server, command, arguments, variables and
//! folder. If anything of that is different, so are the process, its state and its cache. A server that says so can have
//! several processes for the same identity.

pub mod daemon;
pub mod shim;
mod upstream;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The version of what a shim and a daemon say to each other. If it is not the same, the shim does without a daemon.
pub const VERSION: u32 = 1;

/// Variables that every server gets if they are there. They say where things are, and none is a credential.
const ALWAYS: [&str; 12] = [
    "HOME",
    "LANG",
    "LC_ALL",
    "LOGNAME",
    "PATH",
    "SHELL",
    "TERM",
    "TMPDIR",
    "TZ",
    "USER",
    "XDG_CACHE_HOME",
    "XDG_CONFIG_HOME",
];

/// What somebody has decided to share: `mcp.toml` in the lab.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Each server by its name. What is not here is not started.
    pub servers: BTreeMap<String, Shared>,
}

/// A server that may be shared.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shared {
    /// The program.
    pub command: String,
    /// Its arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// Names of the variables that it gets from each session, besides those that say where things are. Sessions with
    /// other values have another process.
    #[serde(default)]
    pub env: Vec<String>,
    /// Where it runs. Without it, where each session is, and then sessions in different folders do not share.
    #[serde(default)]
    pub folder: Option<PathBuf>,
    /// It asks its client for things, such as a form, or it remembers who is there. So each session has its own, that
    /// ends with it.
    #[serde(default)]
    pub private: bool,
    /// How many processes it can have at once, so that a slow answer does not stop the others. Only for one where each
    /// request stands on its own: two that follow each other can go to two processes.
    #[serde(default = "one")]
    pub processes: usize,
    /// Tools whose answers can be given again, and for how many seconds. Only you know which ones they are: that a tool
    /// only reads does not mean that it always says the same.
    #[serde(default)]
    pub cache: BTreeMap<String, u64>,
    /// How long it stays when nobody is there.
    #[serde(default = "ten_minutes")]
    pub idle_seconds: u64,
    /// How long it has to be ready.
    #[serde(default = "half_a_minute")]
    pub start_seconds: u64,
}

/// Nobody needs more processes of one server on one computer.
const MOST_PROCESSES: usize = 64;

fn one() -> usize {
    1
}

fn ten_minutes() -> u64 {
    600
}

fn half_a_minute() -> u64 {
    30
}

impl Config {
    /// Reads the file. If it is not there, nothing is shared.
    pub fn read(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        Ok(lab_core::read_toml(path)?)
    }

    /// The server with this name.
    pub fn server(&self, name: &str) -> Result<&Shared> {
        let server = self.servers.get(name);
        let server = server.with_context(|| format!("nobody has said that the server {name:?} can be shared"))?;
        if !(1..=MOST_PROCESSES).contains(&server.processes) {
            bail!(
                "the server {name:?} wants {} processes, and it can have from 1 to {MOST_PROCESSES}",
                server.processes
            );
        }
        if server.private && server.processes > 1 {
            bail!(
                "the server {name:?} is private, so it has a state for each session and cannot have several processes"
            );
        }
        Ok(server)
    }
}

/// Who a process is for. Two that are not the same in everything never share anything.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Identity {
    /// The name of the server.
    pub server: String,
    /// The program.
    pub command: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// Its variables, and so its credentials.
    pub env: BTreeMap<String, String>,
    /// Where it runs.
    pub folder: PathBuf,
    /// The only session that it is for, if it is not shared.
    pub only: Option<u64>,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Its variables are not for a log.
        f.debug_struct("Identity").field("server", &self.server).field("only", &self.only).finish_non_exhaustive()
    }
}

/// The first line that a shim says.
#[derive(Clone, Serialize, Deserialize)]
struct Hello {
    /// [`VERSION`].
    cc_mcp: u32,
    /// What it wants.
    want: Want,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Want {
    /// To speak with a server. A command never comes this way: only a name that is in the settings.
    Server { name: String, folder: PathBuf, env: BTreeMap<String, String> },
    /// To know how things are.
    Status,
    /// That it ends.
    Stop,
}

/// The first line that a daemon answers.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Welcome {
    /// Why not. Nothing: go on.
    #[serde(default)]
    no: Option<String>,
}

/// Of these variables, those that a server gets.
fn variables(server: &Shared, all: impl Iterator<Item = (String, String)>) -> BTreeMap<String, String> {
    all.filter(|(name, _)| ALWAYS.contains(&name.as_str()) || server.env.contains(name)).collect()
}

/// The socket of a lab.
pub fn socket(lab: &lab_core::lab::Lab) -> PathBuf {
    lab.sockets().join("mcp.sock")
}

/// The folder of the socket, that has to be only ours: what is in it can start programs.
fn private_folder(folder: &Path) -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    match std::fs::DirBuilder::new().mode(0o700).create(folder) {
        Err(problem) if problem.kind() != std::io::ErrorKind::AlreadyExists => {
            return Err(problem).with_context(|| folder.display().to_string());
        }
        _ => {}
    }
    let about = std::fs::symlink_metadata(folder).with_context(|| folder.display().to_string())?;
    if !about.is_dir() || about.uid() != rustix::process::getuid().as_raw() || about.mode() & 0o077 != 0 {
        bail!("{} is not a folder that only you can open", folder.display());
    }
    Ok(())
}

/// How things are in a daemon.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Status {
    /// Its number.
    pub process: u32,
    /// How many shims are connected.
    pub sessions: u64,
    /// Each process.
    pub servers: Vec<ServerStatus>,
}

/// How a server is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ServerStatus {
    /// Its name.
    pub server: String,
    /// `modern` or `legacy`.
    pub era: String,
    /// The process that it has now, if it has one.
    pub process: Option<u32>,
    /// All of them, if it can have several.
    #[serde(default)]
    pub processes: Vec<u32>,
    /// How many sessions share it.
    pub sessions: u64,
    /// Whether it is of only one.
    pub private: bool,
    /// How many requests have gone to it.
    pub requests: u64,
    /// How many were answered from the cache.
    pub cached: u64,
    /// How many wait for an answer.
    pub waiting: u64,
    /// How many times it was started.
    pub starts: u64,
    /// Messages of its that were for nobody that we know.
    pub for_nobody: u64,
}

/// Asks a daemon how things are.
pub fn status(socket: &Path) -> Result<Status> {
    let line = ask(socket, Want::Status)?;
    serde_json::from_str(&line).context("the daemon says something else")
}

/// Asks a daemon to end, and waits until it has.
pub fn stop(socket: &Path) -> Result<()> {
    ask(socket, Want::Stop)?;
    // It has the lock until its last server has ended.
    let lock = std::fs::File::options().append(true).open(socket.with_extension("lock"))?;
    let limit = std::time::Instant::now() + Duration::from_secs(20);
    while rustix::fs::flock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive).is_err() {
        if std::time::Instant::now() > limit {
            bail!("the daemon has not ended in 20 s");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

/// Says one thing and reads one line behind the welcome.
fn ask(socket: &Path, want: Want) -> Result<String> {
    use std::io::{BufRead, BufReader, Read, Write};
    let mut stream = std::os::unix::net::UnixStream::connect(socket).context("there is no daemon")?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut hello = serde_json::to_vec(&Hello { cc_mcp: VERSION, want })?;
    hello.push(b'\n');
    stream.write_all(&hello)?;
    let mut lines = BufReader::new(stream.take(16 * 1024 * 1024));
    let mut line = String::new();
    lines.read_line(&mut line)?;
    let welcome: Welcome = serde_json::from_str(&line).context("the daemon says something else")?;
    if let Some(no) = welcome.no {
        bail!(no);
    }
    line.clear();
    lines.read_line(&mut line)?;
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_gets_what_is_said_and_nothing_else() {
        let config: Config =
            toml::from_str("[servers.docs]\ncommand = 'docs'\nenv = ['DOCS_TOKEN']\ncache = { search = 60 }\n")
                .unwrap();
        let docs = config.server("docs").unwrap();
        assert_eq!((docs.idle_seconds, docs.private), (600, false));
        assert!(config.server("other").is_err());
        let all = [("HOME", "/h"), ("DOCS_TOKEN", "a"), ("AWS_SECRET", "b"), ("CLAUDE_CODE_SESSION_ID", "c")];
        let got = variables(docs, all.into_iter().map(|(a, b)| (a.to_owned(), b.to_owned())));
        assert_eq!(got.keys().collect::<Vec<_>>(), ["DOCS_TOKEN", "HOME"]);
        assert!(toml::from_str::<Config>("[servers.a]\ncommand = 'a'\nshare = true\n").is_err());
    }

    #[test]
    fn the_folder_of_the_socket_is_only_ours() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("s");
        private_folder(&folder).unwrap();
        private_folder(&folder).unwrap();
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(private_folder(&folder).is_err());
        let link = home.path().join("l");
        std::os::unix::fs::symlink(home.path(), &link).unwrap();
        assert!(private_folder(&link).is_err());
    }

    #[test]
    fn an_identity_does_not_say_its_variables() {
        let identity = Identity {
            server: "docs".into(),
            command: "docs".into(),
            args: vec![],
            env: BTreeMap::from([("T".into(), "hidden".into())]),
            folder: "/".into(),
            only: None,
        };
        assert!(!format!("{identity:?}").contains("hidden"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_processes_have_to_be_said_and_are_not_for_a_private_server() {
        let read = |more: &str| toml::from_str::<Config>(&format!("[servers.a]\ncommand = 'a'\n{more}")).unwrap();
        assert_eq!(read("").server("a").unwrap().processes, 1);
        assert_eq!(read("processes = 4").server("a").unwrap().processes, 4);
        assert!(read("private = true").server("a").is_ok());
        for (wrong, why) in [
            ("processes = 0", "from 1 to 64"),
            ("processes = 65", "from 1 to 64"),
            ("processes = 2\nprivate = true", "state for each session"),
        ] {
            let said = read(wrong).server("a").unwrap_err().to_string();
            assert!(said.contains(why), "{said}");
        }
    }
}
