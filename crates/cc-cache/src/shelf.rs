//! Where results are, on disk.
//!
//! ```text
//! entries/<key>     what a command made: a hash of the rest on the first line, and then JSON
//! blobs/<sha256>    content, by what it is
//! asked/<question>  the parts of the last key for a command, to say what changed
//! off/<key>         keys that nobody uses, because running again made something else
//! locks/<key>       who holds it is doing the work
//! log.jsonl         what happened, for the statistics
//! use.lock          shared while somebody reads or writes, exclusive for whoever cleans
//! seal.key          the key of the fingerprints of variables and commands
//! ```
//!
//! Everything is only for its owner. Whatever is damaged is as if it were not there.

use crate::files::copy;
use crate::key::Key;
use anyhow::{Context, Result, bail};
use lab_core::folder::{DEEPEST, Folder, Kind, Mark};
use lab_core::private::{Sealer, sha256};
use lab_core::{RunId, jsonl};
use rustix::fs::{FlockOperation, flock};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The version of what we write.
pub(crate) const VERSION: u32 = 1;
/// How much is kept of what a command prints on each side. Whoever prints more is not kept.
pub(crate) const SAID: usize = 64 << 20;
/// The largest entry that we read.
const LARGEST: u64 = 256 << 20;

/// The results that somebody keeps.
#[derive(Debug)]
pub struct Cache {
    pub(crate) at: PathBuf,
    pub(crate) sealer: Sealer,
}

/// Content that is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blob {
    /// Its SHA-256.
    pub sha: String,
    /// How large it is.
    pub bytes: u64,
}

/// Something that a command made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Output {
    /// Its path from the folder of the command.
    pub path: String,
    /// What it is.
    pub made: Made,
}

/// What an output is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "lowercase")]
pub enum Made {
    /// A file.
    File {
        /// What is in it.
        #[serde(flatten)]
        blob: Blob,
        /// Whether it is a program.
        executable: bool,
    },
    /// A folder.
    Folder,
    /// A link, as it was written. Nobody follows it.
    Link {
        /// Where it goes.
        target: PathBuf,
    },
}

/// What a command made, whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// The version of the entry.
    pub v: u32,
    /// Of which key.
    pub key: String,
    /// The command, without what looks like a secret.
    pub command: String,
    /// What it ended with.
    pub code: i32,
    /// Its standard output.
    pub stdout: Blob,
    /// Its standard error.
    pub stderr: Blob,
    /// Its files.
    pub outputs: Vec<Output>,
    /// When it ran.
    pub at: jiff::Timestamp,
    /// How long it took.
    pub took_ms: f64,
}

impl Kept {
    /// Every content that it needs.
    pub(crate) fn blobs(&self) -> impl Iterator<Item = &Blob> {
        let files = self.outputs.iter().filter_map(|output| match &output.made {
            Made::File { blob, .. } => Some(blob),
            _ => None,
        });
        [&self.stdout, &self.stderr].into_iter().chain(files)
    }
}

/// Something that happened, for the statistics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Line {
    pub at: jiff::Timestamp,
    /// `hit`, `miss`, `checked`, `differs`, `off`.
    pub how: String,
    /// How long everything took.
    pub took_ms: f64,
    /// How long the command had taken, for a hit.
    #[serde(default)]
    pub was_ms: f64,
    /// Why a miss was not kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_kept: Option<String>,
}

/// What the cache has done.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Stats {
    /// Results that were there.
    pub hits: u64,
    /// Results that were not.
    pub misses: u64,
    /// Hits that ran again to compare, and were the same.
    pub checked: u64,
    /// Hits that ran again and were something else.
    pub differed: u64,
    /// Times that somebody asked for a key that is off.
    pub off: u64,
    /// Results that were not kept, by the reason.
    pub not_kept: BTreeMap<String, u64>,
    /// What the hits would have taken, less what they took. An estimate: it uses what the command took the first time.
    pub saved_ms: f64,
    /// How many results there are.
    pub entries: u64,
    /// How many keys are off now.
    pub keys_off: u64,
    /// How large everything is.
    pub bytes: u64,
}

/// A lock on a file. It goes when it is dropped, or when we die.
#[derive(Debug)]
pub(crate) struct Lock(pub File);

/// What there is for a key.
pub(crate) enum There {
    Whole(Box<Kept>),
    Damaged(String),
    Nothing,
}

impl Cache {
    /// Opens the results in this folder, or makes it, only for its owner.
    pub fn open(at: impl Into<PathBuf>) -> Result<Self> {
        let at = at.into();
        let context = || at.display().to_string();
        for part in ["", "entries", "blobs", "asked", "off", "locks", "new"] {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(at.join(part)).with_context(context)?;
        }
        let about = std::fs::metadata(&at).with_context(context)?;
        if about.uid() != rustix::process::geteuid().as_raw() || about.mode() & 0o077 != 0 {
            bail!("{} can be opened by others, and what is there is run: `chmod 700` it, or use another", at.display());
        }
        let sealer = Sealer::open(&at.join("seal.key"))?;
        Ok(Self { at, sealer })
    }

    /// Where it is.
    pub fn path(&self) -> &Path {
        &self.at
    }

    pub(crate) fn entry(&self, key: &str) -> PathBuf {
        self.at.join("entries").join(key)
    }

    pub(crate) fn blob(&self, sha: &str) -> PathBuf {
        self.at.join("blobs").join(sha)
    }

    /// Whoever holds this knows that nobody cleans meanwhile.
    pub(crate) fn in_use(&self) -> Result<Lock> {
        let file = lock_file(&self.at.join("use.lock"))?;
        flock(&file, FlockOperation::LockShared)?;
        Ok(Lock(file))
    }

    /// Whoever holds this knows that nobody else reads or writes.
    pub(crate) fn alone(&self) -> Result<Lock> {
        let file = lock_file(&self.at.join("use.lock"))?;
        let until = Instant::now() + Duration::from_secs(60);
        loop {
            match flock(&file, FlockOperation::NonBlockingLockExclusive) {
                Ok(()) => return Ok(Lock(file)),
                Err(rustix::io::Errno::WOULDBLOCK) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(rustix::io::Errno::WOULDBLOCK) => {
                    bail!("somebody has been using the cache for a minute: try later")
                }
                Err(problem) => return Err(problem.into()),
            }
        }
    }

    /// The turn to do the work of a key. Without waiting, nothing if somebody else has it.
    pub(crate) fn turn(&self, key: &str, wait: bool) -> Result<Option<Lock>> {
        let path = self.at.join("locks").join(key);
        loop {
            let file = lock_file(&path)?;
            let how = if wait { FlockOperation::LockExclusive } else { FlockOperation::NonBlockingLockExclusive };
            match flock(&file, how) {
                Ok(()) => {}
                Err(rustix::io::Errno::WOULDBLOCK) => return Ok(None),
                Err(rustix::io::Errno::INTR) => continue,
                Err(problem) => return Err(problem.into()),
            }
            // Whoever cleans can have taken the file away while we waited. Then the turn is of a file that nobody sees.
            let same = std::fs::metadata(&path).is_ok_and(|there| {
                file.metadata().is_ok_and(|ours| (there.dev(), there.ino()) == (ours.dev(), ours.ino()))
            });
            if same {
                return Ok(Some(Lock(file)));
            }
        }
    }

    /// Whether a key is off, and why.
    pub(crate) fn is_off(&self, key: &str) -> Option<String> {
        std::fs::read_to_string(self.at.join("off").join(key)).ok()
    }

    /// Nobody uses this key from now on.
    pub(crate) fn turn_off(&self, key: &str, why: &str) -> Result<()> {
        jsonl::replace(&self.at.join("off").join(key), why.as_bytes())?;
        self.drop_entry(key)
    }

    /// Uses a key again. Says whether it was off.
    pub fn turn_on(&self, key: &str) -> Result<bool> {
        if key.is_empty() || !key.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            bail!("`{key}` is not a key");
        }
        match std::fs::remove_file(self.at.join("off").join(key)) {
            Ok(()) => Ok(true),
            Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(problem) => Err(problem.into()),
        }
    }

    pub(crate) fn drop_entry(&self, key: &str) -> Result<()> {
        match std::fs::remove_file(self.entry(key)) {
            Err(problem) if problem.kind() != std::io::ErrorKind::NotFound => Err(problem.into()),
            _ => Ok(()),
        }
    }

    /// The parts of the last key for the same question.
    pub(crate) fn last_asked(&self, question: &str) -> Option<BTreeMap<String, String>> {
        let text = std::fs::read(self.at.join("asked").join(question)).ok()?;
        serde_json::from_slice(&text).ok()
    }

    pub(crate) fn remember_asked(&self, key: &Key) -> Result<()> {
        Ok(jsonl::replace(&self.at.join("asked").join(&key.question), &serde_json::to_vec(&key.parts)?)?)
    }

    pub(crate) fn log(&self, line: &Line) -> Result<()> {
        Ok(jsonl::Writer::open(self.at.join("log.jsonl"))?.write(line)?)
    }

    /// What there is for a key, by its own word. Its contents are looked at when they are used.
    pub(crate) fn look(&self, key: &str) -> There {
        let read = || -> Result<Option<Kept>> {
            let file = match File::open(self.entry(key)) {
                Ok(file) => file,
                Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(problem) => return Err(problem.into()),
            };
            let mut text = String::new();
            (&file).take(LARGEST).read_to_string(&mut text)?;
            let (sum, body) = text.split_once('\n').context("it was cut")?;
            if sha256(body.as_bytes()) != sum {
                bail!("it is not what was written");
            }
            let kept: Kept = serde_json::from_str(body)?;
            if kept.v != VERSION || kept.key != key {
                bail!("it is of something else");
            }
            // What was used last goes last. If the disk does not let us say it, it only goes earlier.
            let _ = file.set_modified(std::time::SystemTime::now());
            Ok(Some(kept))
        };
        match read() {
            Ok(Some(kept)) => There::Whole(Box::new(kept)),
            Ok(None) => There::Nothing,
            Err(why) => There::Damaged(format!("the entry is damaged: {why}")),
        }
    }

    /// Writes what a command made. From here on, whoever asks finds it.
    pub(crate) fn keep(&self, kept: &Kept) -> Result<()> {
        let body = serde_json::to_string(kept)?;
        let text = format!("{}\n{body}", sha256(body.as_bytes()));
        Ok(jsonl::replace(&self.entry(&kept.key), text.as_bytes())?)
    }

    /// Keeps what comes from here.
    pub(crate) fn put(&self, from: &mut impl Read) -> Result<Blob> {
        let new = self.at.join("new").join(RunId::fresh().as_str());
        let mut put = || -> Result<Blob> {
            let mut file = lab_core::private::private_file(&new)?;
            let (sha, bytes) = copy(from, &mut file)?;
            // Also if it is already there: that one can be damaged, and this one is not.
            std::fs::rename(&new, self.blob(&sha))?;
            Ok(Blob { sha, bytes })
        };
        put().inspect_err(|_| {
            let _ = std::fs::remove_file(&new);
        })
    }

    /// What was printed, if it is still what it was.
    pub(crate) fn printed(&self, blob: &Blob) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        File::open(self.blob(&blob.sha))?.take(SAID as u64 + 1).read_to_end(&mut bytes)?;
        if sha256(&bytes) != blob.sha {
            bail!("what it printed is damaged");
        }
        Ok(bytes)
    }

    /// Reads what a command made, and keeps it if somebody asks for that. Says which outputs are not there.
    pub(crate) fn collect(&self, folder: &Path, said: &[String], keep: bool) -> Result<(Vec<Output>, Vec<String>)> {
        let root = Folder::open(folder)?;
        let (mut all, mut missing) = (Vec::new(), Vec::new());
        for path in said {
            let there = match root.towards(Path::new(path), None) {
                Ok((inside, name)) => inside.kind(&name)?.map(|kind| (inside, name, kind)),
                Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => None,
                Err(problem) => return Err(problem).with_context(|| path.clone()),
            };
            match there {
                Some((inside, name, kind)) => self.gather(&inside, &name, kind, path, keep, &mut all, DEEPEST)?,
                None => missing.push(path.clone()),
            }
        }
        Ok((all, missing))
    }

    #[expect(clippy::too_many_arguments, reason = "it calls only itself")]
    fn gather(
        &self,
        inside: &Folder,
        name: &std::ffi::OsStr,
        kind: Kind,
        path: &str,
        keep: bool,
        all: &mut Vec<Output>,
        deeper: usize,
    ) -> Result<()> {
        let made = match kind {
            Kind::File => {
                let mut file = inside.read(name).with_context(|| path.to_owned())?;
                let mark = Mark::of(&file)?;
                let blob = if keep {
                    self.put(&mut file)?
                } else {
                    let (sha, bytes) = copy(&mut file, &mut std::io::sink())?;
                    Blob { sha, bytes }
                };
                if Mark::of(&file)? != mark {
                    bail!("somebody still writes in {path}");
                }
                Made::File { blob, executable: crate::files::executable(&file.metadata()?) }
            }
            Kind::Folder => Made::Folder,
            Kind::Link => Made::Link { target: inside.read_link(name)? },
            Kind::Other => bail!("{path} is not a file, a folder or a link"),
        };
        all.push(Output { path: path.to_owned(), made });
        if kind == Kind::Folder {
            let Some(deeper) = deeper.checked_sub(1) else { bail!("{path} is too deep") };
            let inside = inside.enter(name)?;
            for (name, kind) in inside.entries()? {
                let Some(text) = name.to_str() else { bail!("{path} has a name inside that is not text") };
                self.gather(&inside, &name, kind, &format!("{path}/{text}"), keep, all, deeper)?;
            }
        }
        Ok(())
    }

    /// Puts what a command made back in its place. First everything is written next to where it goes, and looked at. Only
    /// if all of it is right does it get its name, so a damaged result changes nothing.
    pub(crate) fn put_back(&self, folder: &Path, outputs: &[Output]) -> Result<()> {
        let root = Folder::open(folder)?;
        let mut waiting: Vec<(&str, OsString)> = Vec::new();
        let place = |path: &str| root.towards(Path::new(path), Some(0o777));
        let mut stage = || -> Result<()> {
            for Output { path, made } in outputs {
                let (inside, name) = place(path).with_context(|| path.clone())?;
                match made {
                    Made::Folder => drop(inside.enter_or_make(&name, 0o777).with_context(|| path.clone())?),
                    Made::Link { target } => {
                        if inside.kind(&name)? == Some(Kind::Link) && inside.read_link(&name)? == *target {
                            continue;
                        }
                        let fresh = fresh();
                        inside.link_to(target, &fresh)?;
                        waiting.push((path, fresh));
                    }
                    Made::File { blob, executable } => {
                        // What is already right is not touched, so whoever looks at its time does not work again.
                        if same(&inside, &name, blob, *executable)? {
                            continue;
                        }
                        let fresh = fresh();
                        let mode = if *executable { 0o777 } else { 0o666 };
                        let mut file = inside.create(&fresh, mode).with_context(|| path.clone())?;
                        waiting.push((path, fresh));
                        let mut from = File::open(self.blob(&blob.sha)).context("its content is not there any more")?;
                        if copy(&mut from, &mut file)?.0 != blob.sha {
                            bail!("the content of {path} is damaged");
                        }
                    }
                }
            }
            Ok(())
        };
        let staged = stage();
        let mut result = staged;
        for (path, fresh) in waiting {
            let (inside, name) = place(path)?;
            if result.is_ok() {
                result = inside.rename(&fresh, &name).with_context(|| format!("{path} cannot be put back"));
            }
            if result.is_err() {
                let _ = inside.unlink(&fresh);
            }
        }
        result
    }

    /// What the cache has done, and how large it is.
    pub fn stats(&self) -> Result<Stats> {
        let mut stats = Stats::default();
        let log = self.at.join("log.jsonl");
        let lines = if log.exists() { jsonl::read_all::<Line>(&log)?.0 } else { Vec::new() };
        for line in lines {
            match line.how.as_str() {
                "hit" => {
                    stats.hits += 1;
                    stats.saved_ms += line.was_ms - line.took_ms;
                }
                "checked" => stats.checked += 1,
                "differs" => stats.differed += 1,
                "off" => stats.off += 1,
                _ => stats.misses += 1,
            }
            if let Some(why) = line.not_kept {
                *stats.not_kept.entry(why).or_default() += 1;
            }
        }
        stats.entries = std::fs::read_dir(self.at.join("entries"))?.count() as u64;
        stats.keys_off = std::fs::read_dir(self.at.join("off"))?.count() as u64;
        for part in ["entries", "blobs", "asked"] {
            for file in std::fs::read_dir(self.at.join(part))? {
                stats.bytes += file?.metadata().map_or(0, |about| about.len());
            }
        }
        Ok(stats)
    }
}

/// Whether what is there is already what it should be.
fn same(inside: &Folder, name: &std::ffi::OsStr, blob: &Blob, executable: bool) -> Result<bool> {
    if inside.kind(name)? != Some(Kind::File) {
        return Ok(false);
    }
    let Ok(mut file) = inside.read(name) else { return Ok(false) };
    let about = file.metadata()?;
    Ok(about.len() == blob.bytes
        && crate::files::executable(&about) == executable
        && copy(&mut file, &mut std::io::sink())?.0 == blob.sha)
}

fn fresh() -> OsString {
    format!(".cc-cache-{}", RunId::fresh()).into()
}

fn lock_file(path: &Path) -> Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false).mode(0o600);
    options.open(path).with_context(|| path.display().to_string())
}

impl Lock {
    /// Says something to those who wait for this turn.
    pub(crate) fn say(&mut self, word: &[u8]) -> Result<()> {
        self.0.set_len(0)?;
        self.0.rewind()?;
        Ok(self.0.write_all(word)?)
    }

    /// What whoever had it before said.
    pub(crate) fn said(&mut self) -> Result<Vec<u8>> {
        let mut word = Vec::new();
        self.0.rewind()?;
        (&self.0).take(64).read_to_end(&mut word)?;
        Ok(word)
    }
}
