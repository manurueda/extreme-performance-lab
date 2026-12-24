// As it is in the beginning.
//! What happened and cannot be undone.

use crate::fate::mark;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;

/// How many sheets are in a pack.
const PACK: usize = 25;

pub struct Ledger {
    file: PathBuf,
    lines: Vec<String>,
}

impl Ledger {
    pub fn open(file: PathBuf) -> io::Result<Self> {
        let text = match fs::read_to_string(&file) {
            Err(why) if why.kind() == io::ErrorKind::NotFound => String::new(),
            text => text?,
        };
        Ok(Self { file, lines: text.lines().map(str::to_owned).collect() })
    }

    /// Writes it down, sealed together with everything before.
    pub fn add(&mut self, what: &str, order: &str, contents: &str) -> io::Result<()> {
        let before = self.lines.last().and_then(|line| line.rsplit(' ').next()).unwrap_or("-");
        let line = format!("{} {what} {order} {:014x}", self.lines.len() + 1, mark(contents));
        let line = format!("{line} {:014x}", mark(&format!("{before} {line}")));
        let mut file = OpenOptions::new().create(true).append(true).open(&self.file)?;
        file.write_all(format!("{line}\n").as_bytes())?;
        file.sync_all()?;
        self.lines.push(line);
        Ok(())
    }

    /// How many sheets are in the tray.
    pub fn tray(&self) -> usize {
        self.lines.iter().fold(0, |tray, line| match line.split(' ').nth(1) {
            Some("load") => PACK,
            Some("print") => tray.saturating_sub(1),
            _ => tray,
        })
    }
}
