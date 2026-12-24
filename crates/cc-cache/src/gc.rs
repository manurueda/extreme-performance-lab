//! Makes room, without taking anything from whoever is using it.

use crate::shelf::{Cache, Kept, Line, There};
use anyhow::Result;
use lab_core::jsonl;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// What may stay.
#[derive(Debug, Clone, Copy)]
pub struct Room {
    /// How much, in bytes. What was used last stays.
    pub bytes: Option<u64>,
    /// How long after its last use.
    pub age: Option<Duration>,
    /// Only say what would go.
    pub only_say: bool,
}

/// What went.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Went {
    /// How many results.
    pub entries: u64,
    /// How many contents that no result needs any more.
    pub blobs: u64,
    /// How large they were.
    pub bytes: u64,
    /// How large what stays is.
    pub left: u64,
    /// Results that would have gone, and somebody is using.
    pub in_use: u64,
}

struct Entry {
    kept: Kept,
    used: SystemTime,
}

fn files(at: &Path) -> Result<Vec<(String, std::fs::Metadata)>> {
    let mut all = Vec::new();
    for file in std::fs::read_dir(at)? {
        let file = file?;
        if let (Ok(name), Ok(about)) = (file.file_name().into_string(), file.metadata()) {
            all.push((name, about));
        }
    }
    Ok(all)
}

impl Cache {
    /// Takes away the results that nobody has used for long, and then those that were used first, until what stays fits.
    pub fn clean(&self, room: Room) -> Result<Went> {
        // Nobody reads or writes meanwhile, so what no entry names is of nobody.
        let _alone = self.alone()?;
        let now = SystemTime::now();
        let old = |used: SystemTime| room.age.is_some_and(|age| now.duration_since(used).unwrap_or_default() > age);
        let mut went = Went::default();

        let mut entries = Vec::new();
        for (name, about) in files(&self.at.join("entries"))? {
            let used = about.modified().unwrap_or(now);
            match self.look(&name) {
                There::Whole(kept) => {
                    // To look is not to use.
                    if let Ok(file) = std::fs::File::open(self.entry(&name)) {
                        let _ = file.set_modified(used);
                    }
                    entries.push(Entry { kept: *kept, used });
                }
                There::Damaged(_) => {
                    went.entries += 1;
                    if !room.only_say {
                        self.drop_entry(&name)?;
                    }
                }
                There::Nothing => {}
            }
        }
        // What was used last is first, and stays while it fits.
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.used));
        let mut needed = BTreeSet::new();
        for Entry { kept, used } in entries {
            let more: u64 = kept.blobs().filter(|blob| !needed.contains(&blob.sha)).map(|blob| blob.bytes).sum();
            let stays = !old(used) && room.bytes.is_none_or(|most| went.left + more <= most);
            // Whoever has the turn of a key is about to use it.
            let turn = if stays { None } else { self.turn(&kept.key, false)? };
            if stays || turn.is_none() {
                went.in_use += u64::from(!stays);
                for blob in kept.blobs() {
                    if needed.insert(blob.sha.clone()) {
                        went.left += blob.bytes;
                    }
                }
                continue;
            }
            went.entries += 1;
            if !room.only_say {
                self.drop_entry(&kept.key)?;
            }
        }
        for (name, about) in files(&self.at.join("blobs"))? {
            if !needed.contains(&name) {
                went.blobs += 1;
                went.bytes += about.len();
                if !room.only_say {
                    std::fs::remove_file(self.blob(&name))?;
                }
            }
        }
        if !room.only_say {
            self.sweep(old)?;
        }
        Ok(went)
    }

    /// What is around the results.
    fn sweep(&self, old: impl Fn(SystemTime) -> bool) -> Result<()> {
        // Somebody died while they wrote these: nobody writes now.
        for (name, _) in files(&self.at.join("new"))? {
            std::fs::remove_file(self.at.join("new").join(name))?;
        }
        for part in ["asked", "off"] {
            for (name, about) in files(&self.at.join(part))? {
                if about.modified().is_ok_and(&old) {
                    std::fs::remove_file(self.at.join(part).join(name))?;
                }
            }
        }
        for (name, _) in files(&self.at.join("locks"))? {
            // Only who has the turn takes its file away. Whoever waits for it sees that and makes another.
            if let Some(_turn) = self.turn(&name, false)? {
                std::fs::remove_file(self.at.join("locks").join(&name))?;
            }
        }
        let log = self.at.join("log.jsonl");
        if log.exists() {
            let mut text = Vec::new();
            for line in jsonl::read_all::<Line>(&log)?.0 {
                let at = Duration::from_millis(u64::try_from(line.at.as_millisecond()).unwrap_or(0));
                if !old(SystemTime::UNIX_EPOCH + at) {
                    serde_json::to_writer(&mut text, &line)?;
                    text.push(b'\n');
                }
            }
            jsonl::replace(&log, &text)?;
        }
        Ok(())
    }
}
