//! Servers and clients of every version, and what is needed to put them together.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// Which programs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    /// Those of the copy.
    New,
    /// Those of the beginning.
    Old,
    /// The code of the beginning, compiled with the protocol of the copy.
    First,
}

/// Compiles a program if it is not compiled yet. Cargo itself takes care of who comes first.
fn program(version: Version, folder: &str, name: &str) -> PathBuf {
    let checks = Path::new(env!("CARGO_MANIFEST_DIR"));
    let (from, target) = match version {
        Version::New => (checks.join("..").join(folder), "new"),
        Version::Old => (checks.join("old").join(folder), "old"),
        Version::First => (checks.join("first").join(folder), "first"),
    };
    let target = checks.join("built").join(target);
    let built = Command::new(env!("CARGO"))
        .args(["build", "--offline", "--quiet", "--manifest-path"])
        .arg(from.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target)
        .output()
        .unwrap();
    assert!(built.status.success(), "{version:?} {folder}: {}", String::from_utf8_lossy(&built.stderr));
    target.join("debug").join(name)
}

/// A folder that goes away.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("stock-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn file(&self) -> PathBuf {
        self.0.join("stock.txt")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A server that ends with the test.
pub struct Server {
    child: Child,
    pub address: String,
}

impl Server {
    pub fn start(version: Version, file: &Path) -> Self {
        Self::try_start(version, file).unwrap_or_else(|why| panic!("the {version:?} server does not begin: {why}"))
    }

    /// Or what it says when it cannot begin.
    pub fn try_start(version: Version, file: &Path) -> Result<Self, String> {
        let mut child = Command::new(program(version, "server", "stockd"))
            .args(["--port", "0", "--file"])
            .arg(file)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        match line.trim_end().strip_prefix("listening on ") {
            Some(address) => Ok(Self { address: address.to_owned(), child }),
            None => {
                let _ = child.kill();
                let said = child.wait_with_output().unwrap();
                assert_eq!(said.status.code(), Some(2), "it ends in another way than with 2");
                Err(String::from_utf8_lossy(&said.stderr).into_owned())
            }
        }
    }

    /// What a client prints and says, and how it ends.
    pub fn ask(&self, version: Version, words: &str) -> (i32, String) {
        let said = Command::new(program(version, "client", "stock"))
            .args(["--server", &self.address])
            .args(words.split(' '))
            .output()
            .unwrap();
        let text = String::from_utf8(said.stdout).unwrap();
        assert!(said.status.success() || text.is_empty(), "it prints an answer and fails: {text}");
        assert!(said.status.success() || !said.stderr.is_empty(), "it fails and does not say why");
        (said.status.code().unwrap(), text)
    }

    /// It has to work, and to print this.
    #[track_caller]
    pub fn says(&self, version: Version, words: &str, expected: &str) {
        assert_eq!(self.ask(version, words), (0, format!("{expected}\n")), "{version:?} client: {words}");
    }

    /// It has to end with this, and to print nothing.
    #[track_caller]
    pub fn fails(&self, version: Version, words: &str, code: i32) {
        assert_eq!(self.ask(version, words), (code, String::new()), "{version:?} client: {words}");
    }

    /// A connection that one writes by hand.
    pub fn connect(&self) -> Wire {
        let stream = TcpStream::connect(&self.address).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        Wire(BufReader::new(stream))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The words of version 1.3, byte by byte.
pub struct Wire(BufReader<TcpStream>);

impl Wire {
    #[track_caller]
    pub fn says(&mut self, line: &str, expected: &str) {
        self.0.get_mut().write_all(format!("{line}\n").as_bytes()).unwrap();
        for expected in expected.lines() {
            let mut said = String::new();
            self.0.read_line(&mut said).unwrap();
            // What comes after the code of a refusal is for people, and can change.
            match expected.strip_suffix(" ...") {
                Some(start) => assert!(said.starts_with(&format!("{start} ")), "{line}: {said}"),
                None => assert_eq!(said, format!("{expected}\n"), "{line}"),
            }
        }
    }
}
