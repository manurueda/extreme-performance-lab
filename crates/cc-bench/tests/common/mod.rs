//! A lab in a folder that goes away, and the program that is tested.
#![allow(dead_code, reason = "each file of tests uses some of it")]

use lab_core::run::RunRecord;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub struct Lab {
    pub folder: tempfile::TempDir,
}

impl Lab {
    pub fn new() -> Self {
        let made = Self { folder: tempfile::tempdir().unwrap() };
        made.write("lab.toml", "site = \"here\"");
        made
    }

    pub fn path(&self) -> &Path {
        self.folder.path()
    }

    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    pub fn command(&self, words: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-bench"));
        command.arg("--lab").arg(self.path()).args(words);
        // Nobody listens there, and nothing of a test goes further than this computer.
        command.env("ANTHROPIC_BASE_URL", "http://127.0.0.1:1");
        if built("cc-resources") {
            command.env("PROGRAMS", programs());
        }
        for name in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
            command.env_remove(name);
        }
        command
    }

    /// What it ended with, its answer, and what it said meanwhile.
    pub fn bench(&self, words: &[&str]) -> (Option<i32>, String, String) {
        said(self.command(words).output().unwrap(), words)
    }

    /// In the order in which they ran.
    pub fn records(&self) -> Vec<RunRecord> {
        let Ok(read) = fs::read_dir(self.path().join("data/runs")) else { return Vec::new() };
        // Without a record it goes on, or somebody stopped it.
        let ended = read.map(|entry| entry.unwrap().path()).filter(|path| path.join("run.json").is_file());
        let mut all: Vec<_> = ended.map(|path| RunRecord::read(&path).unwrap()).collect();
        all.sort_by_key(|record| (record.order, record.copies, record.repetition));
        all
    }

    pub fn folder_of(&self, record: &RunRecord) -> PathBuf {
        self.path().join("data/runs").join(record.run_id.as_str())
    }

    pub fn file_of(&self, record: &RunRecord, name: &str) -> String {
        let path = self.folder_of(record).join(name);
        fs::read_to_string(&path).unwrap_or_else(|problem| panic!("{}: {problem}", path.display()))
    }
}

/// Where Cargo leaves the programs.
pub fn programs() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_cc-bench")).parent().unwrap()
}

/// Whether another of our programs is there. It is if Cargo built it with the one that is tested.
pub fn built(name: &str) -> bool {
    programs().join(name).is_file()
}

pub fn said(output: Output, words: &[&str]) -> (Option<i32>, String, String) {
    let Output { status, stdout, stderr } = output;
    let (out, err) = (String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap());
    eprintln!("cc-bench {words:?}: {status}\n{out}{err}");
    (status.code(), out, err)
}
