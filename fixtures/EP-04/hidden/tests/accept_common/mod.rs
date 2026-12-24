//! Runs `shed`, talks to its server, and reads JSON with a reader of its own.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Whoever does not answer in this time is hanging.
pub const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    /// Reads JSON as it has to be, and says what is wrong in a panic.
    pub fn parse(text: &str) -> Self {
        let mut reader = Reader { text, at: 0 };
        let value = reader.value();
        reader.space();
        assert_eq!(reader.at, text.len(), "there is something after the JSON: {text}");
        value
    }

    pub fn at(&self, name: &str) -> &Self {
        let Self::Object(fields) = self else { panic!("this is not an object: {self:?}") };
        fields.get(name).unwrap_or_else(|| panic!("there is no `{name}` in {self:?}"))
    }

    pub fn text(&self) -> &str {
        let Self::Text(text) = self else { panic!("this is not a text: {self:?}") };
        text
    }

    pub fn list(&self) -> &[Self] {
        let Self::List(list) = self else { panic!("this is not a list: {self:?}") };
        list
    }
}

/// A text as JSON, only with the escapes that it needs.
pub fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> u8 {
        *self.text.as_bytes().get(self.at).unwrap_or_else(|| panic!("the JSON has no end: {}", self.text))
    }

    fn take(&mut self, byte: u8) -> bool {
        let is = self.peek() == byte;
        self.at += usize::from(is);
        is
    }

    fn wants(&mut self, byte: u8) {
        assert!(self.take(byte), "`{}` is missing at byte {} of {}", char::from(byte), self.at, self.text);
    }

    fn space(&mut self) {
        while self.text.as_bytes().get(self.at).is_some_and(|byte| b" \t\r\n".contains(byte)) {
            self.at += 1;
        }
    }

    fn value(&mut self) -> Json {
        self.space();
        match self.peek() {
            b'"' => Json::Text(self.string()),
            b'[' => {
                self.at += 1;
                let mut list = Vec::new();
                self.space();
                while !self.take(b']') {
                    if !list.is_empty() {
                        self.wants(b',');
                    }
                    list.push(self.value());
                    self.space();
                }
                Json::List(list)
            }
            b'{' => {
                self.at += 1;
                let mut fields = BTreeMap::new();
                self.space();
                while !self.take(b'}') {
                    if !fields.is_empty() {
                        self.wants(b',');
                        self.space();
                    }
                    let name = self.string();
                    self.space();
                    self.wants(b':');
                    let value = self.value();
                    assert_eq!(fields.insert(name, value), None, "a field is there twice: {}", self.text);
                    self.space();
                }
                Json::Object(fields)
            }
            _ => {
                let rest = &self.text[self.at..];
                let word = &rest[..rest.find([',', '}', ']', ' ', '\n', '\r', '\t']).unwrap_or(rest.len())];
                self.at += word.len();
                match word {
                    "null" => Json::Null,
                    "true" => Json::Bool(true),
                    "false" => Json::Bool(false),
                    number => Json::Number(number.parse().unwrap_or_else(|_| panic!("`{number}` in {}", self.text))),
                }
            }
        }
    }

    fn string(&mut self) -> String {
        self.wants(b'"');
        let mut units: Vec<u16> = Vec::new();
        loop {
            let letter =
                self.text[self.at..].chars().next().unwrap_or_else(|| panic!("a text has no end: {}", self.text));
            self.at += letter.len_utf8();
            match letter {
                '"' => return String::from_utf16(&units).expect("half of a pair"),
                '\0'..='\u{1f}' => panic!("a control character inside of a text: {:?}", self.text),
                '\\' => {
                    let kind = self.peek();
                    self.at += 1;
                    units.push(match kind {
                        b'n' => 10,
                        b't' => 9,
                        b'r' => 13,
                        b'b' => 8,
                        b'f' => 12,
                        b'"' | b'\\' | b'/' => kind.into(),
                        b'u' => {
                            self.at += 4;
                            u16::from_str_radix(&self.text[self.at - 4..self.at], 16).unwrap()
                        }
                        other => panic!("nobody knows the escape `{}`", char::from(other)),
                    });
                }
                other => units.extend(other.encode_utf16(&mut [0; 2]).iter()),
            }
        }
    }
}

/// The program with a folder of its own, that goes away with this.
pub struct Shed {
    pub folder: PathBuf,
}

/// How a command ended.
pub struct Ended {
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

impl Shed {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("shed-hidden-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        Self { folder: std::env::temp_dir().join(name) }
    }

    /// With two items, `a` and `b`, and as many members as one says, from `m1`.
    pub fn with_members(count: usize) -> Self {
        let shed = Self::new();
        shed.good("item add a --name A");
        shed.good("item add b --name B");
        (1..=count).for_each(|number| drop(shed.good(&format!("member add m{number} --name M{number}"))));
        shed
    }

    pub fn data(&self) -> PathBuf {
        self.folder.join("in here").join("data")
    }

    pub fn run(&self, arguments: &[&str]) -> Ended {
        run(Command::new(env!("CARGO_BIN_EXE_shed")).arg("--data").arg(self.data()).args(arguments))
    }

    /// The lines of a command that has to go well, whose words have no spaces inside.
    pub fn good(&self, command: &str) -> Vec<Json> {
        self.well(&command.split_whitespace().collect::<Vec<_>>())
    }

    pub fn well(&self, arguments: &[&str]) -> Vec<Json> {
        let ended = self.run(arguments);
        assert_eq!(ended.code, Some(0), "{arguments:?}: {}{}", ended.out, ended.err);
        assert!(ended.out.is_empty() || ended.out.ends_with('\n'), "{arguments:?}: the last line has no end");
        ended.out.lines().map(Json::parse).collect()
    }

    pub fn one(&self, command: &str) -> Json {
        let mut lines = self.good(command);
        assert_eq!(lines.len(), 1, "{command}: {lines:?}");
        lines.remove(0)
    }

    /// The code of a command that has to go wrong, as it has to say it.
    pub fn bad(&self, command: &str) -> String {
        self.wrong(&command.split_whitespace().collect::<Vec<_>>())
    }

    pub fn wrong(&self, arguments: &[&str]) -> String {
        let ended = self.run(arguments);
        code_of(&ended).unwrap_or_else(|| panic!("{arguments:?} did not go wrong: {}", ended.out))
    }

    pub fn state(&self, item: &str, on: &str) -> Json {
        self.one(&format!("item show {item} --on {on}"))
    }
}

impl Drop for Shed {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The code of an error, after looking at how it is said. Nothing if there was no error.
pub fn code_of(ended: &Ended) -> Option<String> {
    if ended.code == Some(0) {
        return None;
    }
    let (code, message) = ended.err.split_once(": ").unwrap_or_else(|| panic!("no code in {:?}", ended.err));
    let expected = match code {
        "invalid" => 2,
        "damaged" => 3,
        "unknown" | "exists" | "conflict" | "limit" | "overdue" => 1,
        other => panic!("there is no code `{other}`: {}", ended.err),
    };
    assert_eq!(ended.code, Some(expected), "{}", ended.err);
    assert!(!message.trim().is_empty() && ended.err.trim_end_matches('\n').lines().count() == 1, "{:?}", ended.err);
    assert_eq!(ended.out, "", "an error says nothing on standard output");
    Some(code.to_owned())
}

/// Runs a command that says little, and does not wait for ever.
pub fn run(command: &mut Command) -> Ended {
    let mut child =
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("it starts");
    let began = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if began.elapsed() > PATIENCE {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{command:?} does not end");
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let output = child.wait_with_output().unwrap();
    let text = |bytes| String::from_utf8(bytes).expect("it is UTF-8");
    Ended { code: output.status.code(), out: text(output.stdout), err: text(output.stderr) }
}

/// A server that is running. It is killed with this, without any warning.
pub struct Server {
    child: Child,
    pub address: SocketAddr,
}

impl Server {
    pub fn start(data: &Path, port: u16) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_shed"))
            .arg("--data")
            .arg(data)
            .args(["serve", "--port", &port.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let address = line.strip_prefix("listening on http://").and_then(|rest| rest.strip_suffix('\n'));
        let address: SocketAddr =
            address.and_then(|text| text.parse().ok()).unwrap_or_else(|| panic!("it says {line:?}"));
        assert_eq!(address.ip(), Ipv4Addr::LOCALHOST);
        Self { child, address }
    }

    pub fn is_running(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }

    pub fn connect(&self) -> Client {
        let stream = TcpStream::connect_timeout(&self.address, PATIENCE).expect("the server takes connections");
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        stream.set_write_timeout(Some(PATIENCE)).unwrap();
        stream.set_nodelay(true).unwrap();
        Client { input: BufReader::new(stream) }
    }

    /// One request in a connection of its own.
    pub fn ask(&self, method: &str, address: &str, body: &str) -> Answer {
        let mut client = self.connect();
        client.send(request(method, address, body, "Connection: close\r\n").as_bytes());
        client.answer()
    }

    pub fn get(&self, address: &str) -> Json {
        let answer = self.ask("GET", address, "");
        assert_eq!(answer.status, 200, "{address}: {}", answer.body);
        answer.json()
    }

    pub fn post(&self, address: &str, body: &str) -> Answer {
        self.ask("POST", address, body)
    }

    /// The status and the code of a request that has to go wrong.
    pub fn refuses(&self, method: &str, address: &str, body: &str) -> (u16, String) {
        let answer = self.ask(method, address, body);
        assert!(answer.status >= 400, "{method} {address} {body:.200}: {} {}", answer.status, answer.body);
        let json = answer.json();
        assert!(!json.at("message").text().is_empty());
        (answer.status, json.at("error").text().to_owned())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn request(method: &str, address: &str, body: &str, headers: &str) -> String {
    let length = if body.is_empty() { String::new() } else { format!("Content-Length: {}\r\n", body.len()) };
    format!("{method} {address} HTTP/1.1\r\nHost: localhost\r\n{length}{headers}\r\n{body}")
}

pub struct Client {
    pub input: BufReader<TcpStream>,
}

pub struct Answer {
    pub status: u16,
    /// Their names in small letters.
    pub headers: BTreeMap<String, String>,
    pub body: String,
}

impl Client {
    pub fn send(&mut self, bytes: &[u8]) {
        self.input.get_mut().write_all(bytes).expect("the server reads");
    }

    fn line(&mut self) -> String {
        let mut line = String::new();
        self.input.read_line(&mut line).expect("the server answers in time");
        assert!(line.ends_with("\r\n"), "the answer ends in the middle: {line:?}");
        line.truncate(line.len() - 2);
        line
    }

    pub fn answer(&mut self) -> Answer {
        let first = self.line();
        let status =
            first.strip_prefix("HTTP/1.1 ").and_then(|rest| rest.get(..3)).and_then(|status| status.parse().ok());
        let status = status.unwrap_or_else(|| panic!("this is not an answer: {first}"));
        let mut headers = BTreeMap::new();
        loop {
            let line = self.line();
            let Some((name, value)) = line.split_once(':') else {
                assert_eq!(line, "", "this is not a header");
                break;
            };
            headers.insert(name.to_ascii_lowercase(), value.trim().to_owned());
        }
        let mut body = Vec::new();
        if status == 204 {
            // It never has one.
        } else if headers.get("transfer-encoding").is_some_and(|value| value.eq_ignore_ascii_case("chunked")) {
            loop {
                let size = usize::from_str_radix(self.line().split(';').next().unwrap().trim(), 16).unwrap();
                let mut chunk = vec![0; size];
                self.input.read_exact(&mut chunk).unwrap();
                body.extend(chunk);
                assert_eq!(self.line(), "");
                if size == 0 {
                    break;
                }
            }
        } else if let Some(length) = headers.get("content-length") {
            body = vec![0; length.parse().unwrap()];
            self.input.read_exact(&mut body).expect("the body is as long as it says");
        } else {
            self.input.read_to_end(&mut body).unwrap();
        }
        Answer { status, headers, body: String::from_utf8(body).unwrap() }
    }

    /// Whether the server has closed it, with nothing else to say.
    pub fn is_closed(&mut self) -> bool {
        matches!(self.input.read(&mut [0]), Ok(0))
    }
}

impl Answer {
    pub fn json(&self) -> Json {
        let kind = self.headers.get("content-type").map(|kind| kind.to_ascii_lowercase().replace(' ', ""));
        let good = matches!(kind.as_deref(), Some("application/json" | "application/json;charset=utf-8"));
        assert!(good, "it says that it is {kind:?}: {}", self.body);
        Json::parse(&self.body)
    }
}
