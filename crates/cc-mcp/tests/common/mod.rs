//! Servers that misbehave, and somebody who speaks with them line by line.
#![allow(dead_code, reason = "each file of tests uses some of it")]

use cc_mcp::process::{Incoming, LARGEST, Process, Start};
use cc_mcp::protocol::Tool;
use cc_mcp::proxy;
use cc_mcp::queue::Receiver;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub const PROGRAM: &str = env!("CARGO_BIN_EXE_cc-mcp");
/// Nothing here takes so long, unless it hangs.
pub const LIMIT: Duration = Duration::from_secs(30);

/// Our program with these arguments, and nothing of the variables of whoever runs the tests but these.
pub fn start(args: &[&str], env: &[(&str, &str)]) -> Start {
    let mut all: BTreeMap<String, String> = env.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    all.insert("PATH".into(), std::env::var("PATH").unwrap());
    Start {
        command: PROGRAM.into(),
        args: args.iter().map(ToString::to_string).collect(),
        env: all,
        only_these: true,
        folder: None,
        largest: LARGEST,
    }
}

/// A server for tests, with these faults.
pub fn server(faults: &[&str]) -> Start {
    start(&[&["test-server"], faults].concat(), &[])
}

pub fn tool(name: &str) -> Tool {
    serde_json::from_value(json!({"name": name, "inputSchema": {"type": "object"}})).unwrap()
}

/// Waits until something is so.
pub async fn until(what: &str, mut so: impl FnMut() -> bool) {
    let limit = Instant::now() + LIMIT;
    while !so() {
        assert!(Instant::now() < limit, "never: {what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Somebody who speaks JSON-RPC by hand.
pub struct Raw {
    pub process: Process,
    lines: Receiver<Incoming>,
}

impl Raw {
    pub fn new(start: &Start) -> Self {
        let (process, lines) = Process::start(start).unwrap();
        Self { process, lines }
    }

    pub async fn send(&self, message: Value) {
        self.process.input().send(format!("{message}\n").into_bytes()).await.unwrap();
    }

    pub async fn next(&mut self) -> Value {
        match tokio::time::timeout(LIMIT, self.lines.recv()).await.expect("an answer") {
            Some(Incoming::Line(line)) => serde_json::from_slice(&line).unwrap(),
            other => panic!("{other:?}: {}", self.process.last_words()),
        }
    }

    /// The next one that answers something, and what came before it.
    pub async fn answer(&mut self) -> (Value, Vec<Value>) {
        let mut before = Vec::new();
        loop {
            let next = self.next().await;
            if next.get("method").is_none() {
                return (next, before);
            }
            before.push(next);
        }
    }

    /// Begins as clients of the old age do.
    pub async fn begin(&mut self, capabilities: Value) -> Value {
        let params = json!({"protocolVersion": "2025-11-25", "capabilities": capabilities, "clientInfo": {"name": "t", "version": "1"}});
        self.send(json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": params})).await;
        let answer = self.next().await;
        self.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).await;
        answer
    }

    /// Uses a tool in the old age.
    pub async fn call(&self, id: impl Into<Value>, tool: &str, arguments: Value) {
        let params = json!({"name": tool, "arguments": arguments});
        self.send(json!({"jsonrpc": "2.0", "id": id.into(), "method": "tools/call", "params": params})).await;
    }

    /// Asks something in the new age.
    pub async fn modern(&self, id: impl Into<Value>, method: &str, mut params: Value) {
        params["_meta"]["io.modelcontextprotocol/protocolVersion"] = "2026-07-28".into();
        params["_meta"]["io.modelcontextprotocol/clientCapabilities"] = json!({});
        self.send(json!({"jsonrpc": "2.0", "id": id.into(), "method": method, "params": params})).await;
    }
}

/// A lab with settings for a proxy.
pub struct Lab {
    pub home: tempfile::TempDir,
    daemon: Option<Child>,
}

impl Lab {
    /// With servers for tests: their names, their faults and more settings for each.
    pub fn new(servers: &[(&str, &[&str], &str)]) -> Self {
        let lab = Self { home: tempfile::tempdir().unwrap(), daemon: None };
        let mut text = String::new();
        for (name, faults, more) in servers {
            let args = json!([&["test-server"], *faults].concat());
            text += &format!("[servers.{name}]\ncommand = {PROGRAM:?}\nargs = {args}\n{more}\n");
        }
        std::fs::write(lab.path("mcp.toml"), text).unwrap();
        lab
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.home.path().canonicalize().unwrap().join(name)
    }

    pub fn args(&self, args: &[&str]) -> Vec<String> {
        let lab = self.path("").to_string_lossy().trim_end_matches('/').to_owned();
        ["--lab", &lab].iter().chain(args).map(ToString::to_string).collect()
    }

    pub fn socket(&self) -> PathBuf {
        let root = self.args(&[]).remove(1);
        proxy::socket(&lab_core::lab::Lab::open(root).unwrap())
    }

    /// Starts a daemon, and waits until it listens.
    pub async fn daemon(&mut self) {
        let mut command = Command::new(PROGRAM);
        let child = command.args(self.args(&["proxy", "run"])).stdin(Stdio::null()).spawn().unwrap();
        self.daemon = Some(child);
        let socket = self.socket();
        until("the daemon listens", || proxy::status(&socket).is_ok()).await;
    }

    pub async fn status(&self) -> proxy::Status {
        let socket = self.socket();
        tokio::task::spawn_blocking(move || proxy::status(&socket)).await.unwrap().unwrap()
    }

    /// A shim for a server, that starts no daemon.
    pub fn shim(&self, server: &str, env: &[(&str, &str)]) -> Start {
        let args = self.args(&["shim", server, "--no-start"]);
        start(&args.iter().map(String::as_str).collect::<Vec<_>>(), env)
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let socket = self.socket();
        let _ = proxy::stop(&socket);
        if let Some(daemon) = &mut self.daemon {
            let _ = daemon.kill();
            let _ = daemon.wait();
        }
        if let Some(folder) = socket.parent().filter(|folder| folder.starts_with("/tmp")) {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}
