//! What is in `data/` apart from the runs: the end of it, and encrypting it before.
//!
//! [`lab_core::kept::PLACES`] says what there is and which rule each thing has, and this goes by it. What somebody still
//! writes to stays, and so does what is not in the list, because somebody else put it there. Both are said.

use crate::away::{self, ENDING};
use crate::keep::walk;
use crate::{Error, the_lab};
use jiff::Timestamp;
use lab_core::RunId;
use lab_core::folder::{DEEPEST, Folder, Kind};
use lab_core::kept::{self, Rule};
use lab_core::lab::Lab;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Result as Io, Seek, SeekFrom};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// What to do with what is old.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// Delete what is older than `keep` in `lab.toml` says.
    Delete,
    /// Encrypt what is older than so many days, for whoever `encrypt_to` says.
    Encrypt(u32),
}

/// Something that is old.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Old {
    /// Where, from the folder of the lab.
    pub path: PathBuf,
    /// Only its first lines, and not all of it.
    pub lines: bool,
    /// How large what goes is.
    pub bytes: u64,
    /// How many days ago somebody wrote it. Of lines, the first one.
    pub days: i64,
}

impl std::fmt::Display for Old {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = if self.lines { "its old lines, " } else { "" };
        write!(f, "{}: {what}{} bytes, {} days old", self.path.display(), self.bytes, self.days)
    }
}

/// Something that can be made again.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Cache {
    /// Where, from the folder of the lab.
    pub path: PathBuf,
    /// How large it is.
    pub bytes: u64,
    /// What makes room there.
    pub how: &'static str,
}

/// What there is.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Rest {
    /// What goes, or went.
    pub goes: Vec<Old>,
    /// What would go, or nobody knows, and why it stays.
    pub stays: Vec<(PathBuf, String)>,
    /// What should have gone, and why it did not.
    pub failed: Vec<(PathBuf, String)>,
    /// What this leaves to others.
    pub caches: Vec<Cache>,
}

/// Looks for what is old apart from the runs, and with `yes` deletes or encrypts it. Nobody can begin to write to a thing
/// between the look and the end of it.
pub fn rest(lab: &Lab, what: What, yes: bool, now: Timestamp) -> Result<Rest, Error> {
    let mut all = Rest::default();
    let data = match the_lab(lab)?.enter("data") {
        Ok(data) => data,
        Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => return Ok(all),
        Err(problem) => return Err(lab_core::Error::file(lab.data(), problem).into()),
    };
    if yes && matches!(what, What::Encrypt(_)) {
        away::ready(lab)?;
    }
    let look = Look { lab, what, yes, now };
    for (name, kind) in data.entries().map_err(|source| lab_core::Error::file(data.path(), source))? {
        let path = Path::new("data").join(&name);
        let place = path.to_str().and_then(kept::of);
        match place.map(|place| place.rule) {
            None => all.stays.push((path, "the lab does not know what it is".to_owned())),
            Some(_) if kind == Kind::Link => {
                all.stays.push((path, "it is a link, and we do not follow them".to_owned()))
            }
            Some(Rule::Runs | Rule::Stays(_)) => {}
            Some(Rule::Cache(how)) => match data.enter(&name).and_then(|cache| files(&cache)) {
                Ok(found) => all.caches.push(Cache { path, bytes: found.iter().map(|one| one.1).sum(), how }),
                Err(why) => all.stays.push((path, why.to_string())),
            },
            Some(Rule::Raw) if kind == Kind::Folder => {
                match data.enter(&name).and_then(|one| Ok((one.entries()?, one))) {
                    Ok((entries, folder)) => {
                        for (name, _) in entries {
                            all.take(path.join(&name), look.thing(&folder, &name, &path.join(&name)));
                        }
                    }
                    Err(why) => all.stays.push((path, why.to_string())),
                }
            }
            // One that was turned over or put away has no more lines to come.
            Some(Rule::Lines) if place.is_some_and(|place| Path::new(place.path) == path) => {
                all.take(path.clone(), look.lines(&data, &name, &path));
            }
            Some(Rule::Raw | Rule::Lines) => all.take(path.clone(), look.thing(&data, &name, &path)),
        }
    }
    Ok(all)
}

/// What came out of one.
enum Found {
    Nothing,
    Held,
    Goes(Old),
}

impl Rest {
    fn take(&mut self, path: PathBuf, found: Result<Found, Error>) {
        match found {
            Ok(Found::Nothing) => {}
            Ok(Found::Held) => self.stays.push((path, "somebody still writes to it".to_owned())),
            Ok(Found::Goes(old)) => self.goes.push(old),
            Err(why) => self.failed.push((path, why.to_string())),
        }
    }
}

struct Look<'a> {
    lab: &'a Lab,
    what: What,
    yes: bool,
    now: Timestamp,
}

impl Look<'_> {
    fn days(&self, since: Timestamp) -> i64 {
        self.now.duration_since(since).as_secs().div_euclid(24 * 3600)
    }

    /// Whether what is this old goes. What is encrypted stays as long as the record of a run would.
    fn goes(&self, days: i64, sealed: bool) -> bool {
        let keep = &self.lab.config.keep;
        match self.what {
            What::Encrypt(after) => !sealed && days >= i64::from(after),
            What::Delete => days >= i64::from(if sealed { keep.runs_days } else { keep.raw_days }),
        }
    }

    /// A file or a folder that goes whole.
    fn thing(&self, folder: &Folder, name: &OsStr, path: &Path) -> Result<Found, Error> {
        let failed = |source| Error::from(lab_core::Error::file(path, source));
        let kind = folder.kind(name).map_err(failed)?;
        // Held until the end of this.
        let (file, inside);
        let (free, found) = match kind {
            Some(Kind::File) => {
                file = folder.read(name).map_err(failed)?;
                let mark = lab_core::folder::Mark::of(&file).map_err(failed)?;
                (kept::free(&file), vec![(PathBuf::from(name), mark.bytes, mark.changed.0)])
            }
            Some(Kind::Folder) => {
                inside = folder.enter(name).map_err(failed)?;
                (kept::free(&inside), files(&inside).map_err(failed)?)
            }
            _ => return Ok(Found::Nothing),
        };
        // An empty folder says nothing of its age, and costs nothing.
        let newest = found.iter().map(|(_, _, changed)| *changed).max();
        let Some(newest) = newest.and_then(|changed| Timestamp::from_second(changed).ok()) else {
            return Ok(Found::Nothing);
        };
        let days = self.days(newest);
        let sealed = found.iter().all(|(path, _, _)| path.to_string_lossy().ends_with(ENDING));
        if !self.goes(days, sealed) {
            return Ok(Found::Nothing);
        }
        if !free.map_err(failed)? {
            return Ok(Found::Held);
        }
        if self.yes {
            match (self.what, kind) {
                (What::Delete, _) => folder.remove(name).map_err(failed)?,
                (What::Encrypt(_), Some(Kind::Folder)) => away::folder(self.lab, &folder.enter(name).map_err(failed)?)?,
                (What::Encrypt(_), _) => drop(away::one(self.lab, folder, &name.to_owned())?),
            }
        }
        let bytes = found.iter().map(|(_, bytes, _)| bytes).sum();
        Ok(Found::Goes(Old { path: path.to_owned(), lines: false, bytes, days }))
    }

    /// The old lines of a file with events.
    fn lines(&self, folder: &Folder, name: &OsStr, path: &Path) -> Result<Found, Error> {
        let failed = |source| Error::from(lab_core::Error::file(path, source));
        let mut file = folder.read(name).map_err(failed)?;
        let free = kept::free(&file).map_err(failed)?;
        let Some((cut, first)) = self.old_lines(&file).map_err(failed)? else {
            // Nobody can say when its lines were written.
            drop(file);
            return self.thing(folder, name, path);
        };
        if cut == 0 {
            return Ok(Found::Nothing);
        }
        if !free {
            return Ok(Found::Held);
        }
        let whole = file.metadata().map_err(failed)?.len() == cut;
        if self.yes {
            // `telemetry.jsonl` leaves `telemetry.20261224T….jsonl`. If we are killed before that one is encrypted, it is
            // there as any other, and nothing is lost.
            let known = name.to_string_lossy();
            let (stem, ending) = known.rsplit_once('.').unwrap_or((&known, "jsonl"));
            let turned = format!("{stem}.{}.{ending}", RunId::fresh());
            if self.what != What::Delete {
                part(folder, &mut file, 0..cut, &turned).map_err(failed)?;
            }
            if whole {
                folder.unlink(name).map_err(failed)?;
            } else {
                let rest = format!("{stem}.{}.{ending}", RunId::fresh());
                let end = file.metadata().map_err(failed)?.len();
                part(folder, &mut file, cut..end, &rest).and_then(|()| folder.rename(&rest, name)).map_err(failed)?;
            }
            folder.sync().map_err(failed)?;
            // Whoever waits to write, waits no longer.
            drop(file);
            if self.what != What::Delete {
                away::one(self.lab, folder, &turned.into())?;
            }
        }
        Ok(Found::Goes(Old { path: path.to_owned(), lines: !whole, bytes: cut, days: self.days(first) }))
    }

    /// Where the lines end that are old, and when the first one was written. Nothing if nobody understands any. They are in
    /// the order in which they were written. One that nobody understands goes with an old one that comes after it, and so
    /// does one of a day that has not come yet: the clock was wrong then.
    fn old_lines(&self, file: &File) -> Io<Option<(u64, Timestamp)>> {
        #[derive(serde::Deserialize)]
        struct When {
            utc: Timestamp,
        }
        let mut lines = BufReader::with_capacity(1 << 16, file);
        let (mut at, mut cut, mut first, mut line) = (0, 0, None, Vec::new());
        loop {
            line.clear();
            at += match lines.read_until(b'\n', &mut line)? {
                0 => break,
                read => read as u64,
            };
            if let Ok(When { utc }) = serde_json::from_slice(&line)
                && utc <= self.now
            {
                first = first.or(Some(utc));
                if !self.goes(self.days(utc), false) {
                    break;
                }
                cut = at;
            }
        }
        Ok(first.map(|first| (cut, first)))
    }
}

fn files(folder: &Folder) -> Io<Vec<(PathBuf, u64, i64)>> {
    let mut all = Vec::new();
    walk(folder, Path::new(""), &mut all, DEEPEST)?;
    Ok(all)
}

/// Writes a part of a file into a new one, or nothing.
fn part(folder: &Folder, from: &mut File, bytes: Range<u64>, name: &str) -> Io<()> {
    from.seek(SeekFrom::Start(bytes.start))?;
    let mut to = folder.create(name, 0o600)?;
    let done = std::io::copy(&mut from.take(bytes.end - bytes.start), &mut to).and_then(|_| to.sync_all());
    done.inspect_err(|_| drop(folder.remove(name)))
}
