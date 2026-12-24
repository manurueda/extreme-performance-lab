//! Files with one JSON object on each line.
//!
//! Several programs can add lines to the same file at once: each line goes in one write to a file opened for appending,
//! so lines do not cut each other. If a program dies halfway, only its last line is broken, and whoever reads skips it
//! and counts it.

use crate::Error;
use serde::{Serialize, de::DeserializeOwned};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::marker::PhantomData;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// Adds lines to a file.
#[derive(Debug)]
pub struct Writer {
    path: PathBuf,
    file: File,
    line: Vec<u8>,
}

impl Writer {
    /// Opens the file, or makes it, readable only by its owner.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, Error> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| Error::file(parent, source))?;
        }
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&path)
            .map_err(|source| Error::file(&path, source))?;
        Ok(Self { path, file, line: Vec::with_capacity(512) })
    }

    /// Adds one line. When this returns, whoever opens the file sees it.
    pub fn write(&mut self, value: &impl Serialize) -> Result<(), Error> {
        self.line.clear();
        serde_json::to_writer(&mut self.line, value).map_err(|problem| Error::content(&self.path, problem))?;
        self.line.push(b'\n');
        self.file.write_all(&self.line).map_err(|source| Error::file(&self.path, source))
    }

    /// Where it writes.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Reads the lines of a file one after another, and goes on after one that it does not understand.
#[derive(Debug)]
pub struct Reader<T> {
    path: PathBuf,
    lines: BufReader<File>,
    number: u64,
    broken: u64,
    of: PhantomData<T>,
}

impl<T: DeserializeOwned> Reader<T> {
    /// Opens the file.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, Error> {
        let path = path.into();
        let file = File::open(&path).map_err(|source| Error::file(&path, source))?;
        Ok(Self { path, lines: BufReader::with_capacity(1 << 16, file), number: 0, broken: 0, of: PhantomData })
    }

    /// How many lines were not what they should, until now. Whoever reads says so if there are any.
    pub fn broken(&self) -> u64 {
        self.broken
    }
}

impl<T: DeserializeOwned> Iterator for Reader<T> {
    type Item = Result<T, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        let mut line = Vec::new();
        loop {
            line.clear();
            match self.lines.read_until(b'\n', &mut line) {
                Ok(0) => return None,
                Ok(_) => self.number += 1,
                Err(source) => return Some(Err(Error::file(&self.path, source))),
            }
            if line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            match serde_json::from_slice(&line) {
                Ok(value) => return Some(Ok(value)),
                Err(_) => self.broken += 1,
            }
        }
    }
}

/// Reads a whole file, and how many of its lines were broken.
pub fn read_all<T: DeserializeOwned>(path: &Path) -> Result<(Vec<T>, u64), Error> {
    let mut reader = Reader::open(path)?;
    let mut all = Vec::new();
    for one in reader.by_ref() {
        all.push(one?);
    }
    Ok((all, reader.broken()))
}

/// Puts this in the file, whole or not at all: whoever reads finds the old one or the new one.
pub fn replace(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let failed = |source| Error::file(path, source);
    let folder = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder).map_err(failed)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let fresh = folder.join(format!(".{name}.{}", crate::RunId::fresh()));
    let written = crate::private::private_file(&fresh)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .and_then(|()| std::fs::rename(&fresh, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&fresh);
    }
    written.map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_of_many_writers_do_not_cut_each_other() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("deep/events.jsonl");
        std::thread::scope(|scope| {
            for writer in 0..8 {
                let path = path.clone();
                scope.spawn(move || {
                    let mut file = Writer::open(path).unwrap();
                    for line in 0..200 {
                        file.write(&(writer, line, "x".repeat(300))).unwrap();
                    }
                });
            }
        });
        let (all, broken) = read_all::<(u32, u32, String)>(&path).unwrap();
        assert_eq!((all.len(), broken), (1600, 0));
    }

    #[test]
    fn a_line_that_was_cut_costs_only_itself() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("events.jsonl");
        std::fs::write(&path, "1\n\n2\n{\"half\": \n3\n4").unwrap();
        assert_eq!(read_all::<u32>(&path).unwrap(), (vec![1, 2, 3, 4], 1));
    }

    #[test]
    fn replacing_leaves_nothing_behind() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("run.json");
        replace(&path, b"one").unwrap();
        replace(&path, b"two").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
        assert!(replace(folder.path(), b"a folder is not a file").is_err());
    }
}
