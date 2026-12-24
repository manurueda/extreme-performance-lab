//! A repository to try things in.
#![allow(dead_code, reason = "each file of tests uses some of it")]

use cc_index::{Filter, Index, Options, Page, Source, Store};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Place {
    home: tempfile::TempDir,
}

impl Place {
    /// An empty repository, and next to it a lab.
    pub fn new() -> Self {
        let place = Self { home: tempfile::tempdir().unwrap() };
        std::fs::create_dir_all(place.code()).unwrap();
        place.git(&["init", "--quiet", "--initial-branch=main"]);
        place
    }

    pub fn path(&self, name: &str) -> PathBuf {
        // macOS has a link in the way to its temporary folder, and Git says where things really are.
        self.home.path().canonicalize().unwrap().join(name)
    }

    pub fn code(&self) -> PathBuf {
        self.path("code")
    }

    pub fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        write(&self.code(), name, text);
    }

    pub fn git(&self, args: &[&str]) -> String {
        let done = Command::new("git")
            .current_dir(self.code())
            .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "-c", "commit.gpgsign=false"])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .output()
            .unwrap();
        assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
        String::from_utf8(done.stdout).unwrap().trim().to_owned()
    }

    pub fn commit(&self) -> String {
        self.git(&["add", "--all"]);
        self.git(&["commit", "--quiet", "--message", "more"]);
        self.git(&["rev-parse", "HEAD"])
    }

    pub fn store(&self) -> Store {
        Store::open(&self.path("index")).unwrap()
    }

    pub fn index(&self) -> Index {
        Index::new(self.store(), Source::Folder(self.code()))
    }

    pub fn program(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-index"));
        command.env_remove("CC_LAB_HOME").current_dir(self.code()).arg("--lab").arg(self.path("lab"));
        command
    }
}

pub fn write(root: &Path, name: &str, text: impl AsRef<[u8]>) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// `path:line` of everything that has this text.
pub fn search(index: &Index, text: &str) -> Vec<String> {
    let options = Options { literal: true, ..Options::default() };
    let answer = index.search(text, &options, &Filter::default(), Page::default()).unwrap();
    answer.found.iter().map(|one| format!("{}:{}", one.path, one.line)).collect()
}
