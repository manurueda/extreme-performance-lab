//! A small client of the Language Server Protocol: it starts a server, waits until it has read the code, and asks for
//! definitions and references.

use crate::process::Group;
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// No message of a server that we want is larger.
const LARGEST: usize = 64 * 1024 * 1024;

/// A place in a file, as people count: from 1, and columns in bytes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// The file.
    pub path: PathBuf,
    /// The line, from 1.
    pub line: u64,
    /// The byte in the line, from 1.
    pub column: u64,
}

/// A server that is running.
pub struct Server {
    write: ChildStdin,
    messages: Receiver<Result<Value>>,
    next: i64,
    limit: Duration,
    /// Columns are bytes, and not the units of UTF-16.
    bytes: bool,
    ready: bool,
    // The last one: it ends when nobody writes to it any more.
    _child: Group,
}

impl Server {
    /// Starts one for the code in this folder, and waits until it says that it has read it all.
    pub fn start(program: &Path, args: &[String], root: &Path, limit: Duration) -> Result<Self> {
        let mut command = Command::new(program);
        command.args(args).current_dir(root).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child =
            Group::start(&mut command).with_context(|| format!("{} cannot be started", program.display()))?;
        let write = child.0.stdin.take().context("it has a standard input")?;
        let read = child.0.stdout.take().context("it has a standard output")?;
        let (tell, messages) = mpsc::sync_channel(1024);
        std::thread::spawn(move || {
            let mut read = BufReader::new(read);
            loop {
                let message = receive(&mut read);
                let last = message.is_err();
                if tell.send(message).is_err() || last {
                    return;
                }
            }
        });
        let mut server = Self { write, messages, next: 0, limit, bytes: false, ready: false, _child: child };
        let uri = to_uri(root);
        let answer = server.ask(
            "initialize",
            json!({
                "processId": std::process::id(),
                "rootUri": uri,
                "workspaceFolders": [{"uri": uri, "name": "root"}],
                "capabilities": {
                    "general": {"positionEncodings": ["utf-8", "utf-16"]},
                    "textDocument": {"definition": {"linkSupport": false}, "references": {}},
                    "workspace": {"symbol": {}, "configuration": true, "workspaceFolders": true},
                    "window": {"workDoneProgress": true},
                    "experimental": {"serverStatusNotification": true},
                },
                // Nothing of the code that it reads is executed, and nothing is compiled.
                "initializationOptions": {
                    "checkOnSave": false,
                    "cachePriming": {"enable": false},
                    "cargo": {"buildScripts": {"enable": false}},
                    "procMacro": {"enable": false},
                },
            }),
        )?;
        server.bytes = answer["capabilities"]["positionEncoding"] == "utf-8";
        server.send(&json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}))?;
        let deadline = Instant::now() + limit;
        while !server.ready {
            server.hear(deadline).context("it never said that it had read the code")?;
        }
        Ok(server)
    }

    /// Where what is at this place is defined, and how many bytes the answer had.
    pub fn definition(&mut self, at: &Place) -> Result<(Vec<Place>, u64)> {
        let params = self.position(at)?;
        let answer = self.ask("textDocument/definition", params)?;
        self.places(&answer)
    }

    /// Where what is at this place is used, and how many bytes the answer had.
    pub fn references(&mut self, at: &Place) -> Result<(Vec<Place>, u64)> {
        let mut params = self.position(at)?;
        params["context"] = json!({"includeDeclaration": false});
        let answer = self.ask("textDocument/references", params)?;
        self.places(&answer)
    }

    /// Where something with exactly this name is defined, and how many bytes the answer had.
    pub fn named(&mut self, name: &str) -> Result<(Vec<Place>, u64)> {
        // `#` asks rust-analyzer for functions too, and not only for types.
        let answer = self.ask("workspace/symbol", json!({"query": format!("{name}#")}))?;
        let exact: Vec<Value> =
            answer.as_array().into_iter().flatten().filter(|one| one["name"] == name).cloned().collect();
        let locations: Vec<Value> = exact.iter().map(|one| one["location"].clone()).collect();
        Ok((self.places(&Value::Array(locations))?.0, answer.to_string().len() as u64))
    }

    fn position(&self, at: &Place) -> Result<Value> {
        let column = at.column.saturating_sub(1) as usize;
        let character = if self.bytes {
            column
        } else {
            let line = line(&at.path, at.line)?;
            let before = line.get(..column).context("that line has no such column")?;
            String::from_utf8_lossy(before).encode_utf16().count()
        };
        Ok(json!({
            "textDocument": {"uri": to_uri(&at.path)},
            "position": {"line": at.line.saturating_sub(1), "character": character},
        }))
    }

    fn places(&self, answer: &Value) -> Result<(Vec<Place>, u64)> {
        let all = match answer {
            Value::Null => &[][..],
            Value::Array(all) => all,
            one => std::slice::from_ref(one),
        };
        let mut places = Vec::new();
        for one in all {
            // The name inside of what is defined, if it tells them apart.
            let uri = one["uri"].as_str().or(one["targetUri"].as_str()).context("a place without a file")?;
            let range = if one["range"].is_object() { &one["range"] } else { &one["targetSelectionRange"] };
            let number = |name: &str| range["start"][name].as_u64().context("a place without a line");
            let (row, character) = (number("line")?, number("character")? as usize);
            let Some(path) = from_uri(uri) else { continue };
            let column = if self.bytes {
                character
            } else {
                let units: Vec<u16> =
                    String::from_utf8_lossy(&line(&path, row + 1)?).encode_utf16().take(character).collect();
                String::from_utf16_lossy(&units).len()
            };
            places.push(Place { path, line: row + 1, column: column as u64 + 1 });
        }
        Ok((places, answer.to_string().len() as u64))
    }

    /// Asks and waits. A server that is still thinking about a change says so, and then it is asked again: nothing that
    /// we ask changes anything.
    fn ask(&mut self, method: &str, params: Value) -> Result<Value> {
        let deadline = Instant::now() + self.limit;
        loop {
            self.next += 1;
            let id = self.next;
            self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
            let answer = loop {
                let message = self.hear(deadline).with_context(|| method.to_owned())?;
                if message.get("method").is_none() && message["id"] == id {
                    break message;
                }
            };
            match answer["error"]["code"].as_i64() {
                None => return Ok(answer["result"].clone()),
                // Content modified, or cancelled by the server.
                Some(-32801 | -32802) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
                Some(code) => bail!("{method}: {code} {}", answer["error"]["message"].as_str().unwrap_or_default()),
            }
        }
    }

    /// The next message. What the server asks us is answered here.
    fn hear(&mut self, deadline: Instant) -> Result<Value> {
        let left = deadline.saturating_duration_since(Instant::now());
        let message = match self.messages.recv_timeout(left) {
            Ok(message) => message?,
            Err(RecvTimeoutError::Timeout) => bail!("no answer in {} s", self.limit.as_secs_f64()),
            Err(RecvTimeoutError::Disconnected) => bail!("the server has ended"),
        };
        match (message["method"].as_str(), message.get("id")) {
            (Some(method), Some(id)) => {
                let result = match method {
                    // It has no settings but those that we gave at the beginning.
                    "workspace/configuration" => {
                        let items = message["params"]["items"].as_array().map_or(0, Vec::len);
                        json!(vec![Value::Null; items])
                    }
                    _ => Value::Null,
                };
                self.send(&json!({"jsonrpc": "2.0", "id": id, "result": result}))?;
            }
            (Some("experimental/serverStatus"), None) => {
                let status = &message["params"];
                if status["health"] == "error" {
                    bail!("the server cannot read this code: {}", status["message"].as_str().unwrap_or("no reason"));
                }
                self.ready |= status["quiescent"] == true;
            }
            _ => {}
        }
        Ok(message)
    }

    fn send(&mut self, message: &Value) -> Result<()> {
        let body = message.to_string();
        write!(self.write, "Content-Length: {}\r\n\r\n{body}", body.len())
            .and_then(|()| self.write.flush())
            .context("the server does not listen any more")
    }
}

fn receive(read: &mut impl BufRead) -> Result<Value> {
    let mut length = None;
    loop {
        let mut header = String::new();
        if read.take(4096).read_line(&mut header).context("the server")? == 0 {
            bail!("the server has ended");
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = Some(value.trim().parse::<usize>().context("a length that is no number")?);
        }
    }
    let length = length.filter(|length| *length <= LARGEST).context("a message without a good length")?;
    let mut body = vec![0; length];
    read.read_exact(&mut body).context("half a message")?;
    serde_json::from_slice(&body).context("a message that is no JSON")
}

fn line(path: &Path, number: u64) -> Result<Vec<u8>> {
    let content = std::fs::read(path).with_context(|| path.display().to_string())?;
    let line = content.split(|byte| *byte == b'\n').nth(number.saturating_sub(1) as usize);
    line.map(<[u8]>::to_vec).with_context(|| format!("{} has no line {number}", path.display()))
}

fn to_uri(path: &Path) -> String {
    use std::fmt::Write as _;
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().iter().fold("file://".to_owned(), |mut uri, byte| {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(byte) {
            uri.push(char::from(*byte));
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
        uri
    })
}

fn from_uri(uri: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let mut rest = uri.strip_prefix("file://")?.as_bytes();
    let mut path = Vec::new();
    while let Some((byte, after)) = rest.split_first() {
        rest = after;
        if *byte == b'%' {
            let (code, after) = rest.split_at_checked(2)?;
            path.push(u8::from_str_radix(std::str::from_utf8(code).ok()?, 16).ok()?);
            rest = after;
        } else {
            path.push(*byte);
        }
    }
    path.starts_with(b"/").then(|| PathBuf::from(std::ffi::OsString::from_vec(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_of_files_go_and_come() {
        for path in ["/a/b.rs", "/with space/ñ#?.rs", "/100%/x"] {
            assert_eq!(from_uri(&to_uri(Path::new(path))).unwrap(), Path::new(path));
        }
        assert_eq!(to_uri(Path::new("/a b")), "file:///a%20b");
        assert_eq!(from_uri("https://example.com"), None);
        assert_eq!(from_uri("file:///a%2"), None);
    }

    #[test]
    fn messages_that_make_no_sense_are_an_error() {
        let read = |bytes: &str| receive(&mut BufReader::new(bytes.as_bytes()));
        assert_eq!(read("Content-Length: 2\r\nOther: x\r\n\r\n{}").unwrap(), json!({}));
        for bad in [
            "",
            "Content-Length: 5\r\n\r\n{}",
            "X: 1\r\n\r\n{}",
            "Content-Length: 99999999999\r\n\r\n",
            "Content-Length: 1\r\n\r\n{",
        ] {
            assert!(read(bad).is_err(), "{bad:?}");
        }
    }
}
