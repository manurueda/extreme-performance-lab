//! Starts the real program on a folder of its own, for the hidden tests.
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

/// A folder that goes away with the test.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("kv-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// The database, as it is now, in another folder.
    pub fn copy(&self) -> Self {
        let copy = Self::new();
        for name in ["log", "snapshot"] {
            if self.file(name).exists() {
                std::fs::copy(self.file(name), copy.file(name)).unwrap();
            }
        }
        copy
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What the program answered, and what it ended with.
pub fn run(folder: &Path, commands: &str) -> (Vec<String>, i32) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kv"))
        .arg(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // On a thread, because the program answers while it reads.
    let mut stdin = child.stdin.take().unwrap();
    let commands = commands.to_owned();
    let writer = std::thread::spawn(move || {
        // A program that does not read to the end is not a problem of whoever writes.
        let _ = stdin.write_all(commands.as_bytes());
    });
    let output = child.wait_with_output().unwrap();
    writer.join().unwrap();
    let lines = String::from_utf8(output.stdout).unwrap().lines().map(str::to_owned).collect();
    (lines, output.status.code().expect("nobody killed it"))
}

/// Runs commands that all have to go well.
pub fn good(folder: &Path, commands: &str) -> Vec<String> {
    let (lines, code) = run(folder, commands);
    assert_eq!(code, 0, "{commands}\n{lines:?}");
    lines
}
