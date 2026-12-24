//! Which files a revision has, and which piece of the index each one is.

use crate::git;
use crate::pieces::PieceId;
use crate::symbols::Language;
use crate::table::{Cursor, Problem, Table, Writer, put, put_bytes};
use anyhow::{Context, Result};
use rustix::fs::Stat;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A file above this is not in the index. Every answer says how many there are.
pub const LARGEST: u64 = 16 * 1024 * 1024;

/// Which code somebody asks about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The files of this folder as they are now, with what nobody has committed. If it is inside of a worktree of Git,
    /// the whole worktree, without what Git ignores.
    Folder(PathBuf),
    /// A commit of the repository that has this folder, whatever the files on the disk say.
    Commit(PathBuf, String),
}

/// What an answer is about. Two answers with the same `files` are about exactly the same code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Revision {
    /// The commit. Nothing if there is no Git, or no commit yet.
    pub commit: Option<String>,
    /// How many files are not as in that commit, new ones included. Nothing if there is no commit.
    pub changed: Option<u64>,
    /// The fingerprint of every path with its content.
    pub files: String,
}

impl std::fmt::Display for Revision {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.commit {
            Some(commit) => write!(f, "commit {}", commit.get(..12).unwrap_or(commit))?,
            None => f.write_str("no commit")?,
        }
        match self.changed {
            Some(0) | None => {}
            Some(1) => f.write_str(" with 1 file changed")?,
            Some(changed) => write!(f, " with {changed} files changed")?,
        }
        write!(f, ", files {}", self.files.get(..12).unwrap_or(&self.files))
    }
}

/// Why a file is not in the index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOut {
    /// It has a zero in it, so it is no text.
    Binary,
    /// It has more than [`LARGEST`].
    TooLarge,
}

/// One file of a revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// From the root, with `/`.
    pub path: String,
    /// What is in it.
    pub piece: PieceId,
    /// Why it is not in the index, if it is not.
    pub left_out: Option<LeftOut>,
    /// What identifies its content without reading it.
    pub mark: Mark,
}

/// What identifies a content without reading it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    /// What the disk says about a file: its number, its size, and when it and what is said about it changed.
    Disk([u64; 4]),
    /// The name of the blob in Git.
    Blob(String),
    /// Nothing does: it changed so recently that it could change again without the disk saying so.
    Fresh,
}

/// All the files of a revision, by their path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Files {
    /// Where they are, or the repository that has them.
    pub root: PathBuf,
    /// What they are.
    pub revision: Revision,
    /// Each of them, in order.
    pub entries: Vec<Entry>,
    /// Those whose path is no UTF-8. They are in no answer.
    pub strange_paths: u64,
    /// The fingerprint of all that decides how many files are changed. Nothing if it cannot be trusted next time.
    pub state: Option<String>,
}

impl Files {
    /// How many files are not in the index, for each reason: binary ones and too large ones.
    pub fn left_out(&self) -> (u64, u64) {
        let count = |why| self.entries.iter().filter(|entry| entry.left_out == Some(why)).count() as u64;
        (count(LeftOut::Binary), count(LeftOut::TooLarge))
    }

    /// The files that a source has now. Those that have the same mark as in `before` are not read again. Each one that
    /// is read goes to `read`, with its piece and its content, from several threads.
    pub fn list(source: &Source, before: Option<&Files>, read: &(dyn Fn(PieceId, &[u8]) + Sync)) -> Result<Self> {
        match source {
            Source::Folder(folder) => Self::on_disk(folder, before, read),
            Source::Commit(folder, revision) => Self::in_commit(folder, revision, before, read),
        }
    }

    fn on_disk(folder: &Path, before: Option<&Files>, read: &(dyn Fn(PieceId, &[u8]) + Sync)) -> Result<Self> {
        let (root, listing) = match git::place(folder)? {
            Some((root, index)) => {
                let listing = Listing::of_git(&root, &index)?;
                (root, listing)
            }
            None => {
                let root = std::fs::canonicalize(folder).with_context(|| folder.display().to_string())?;
                let listing = Listing::of_folder(&root)?;
                (root, listing)
            }
        };
        let known: HashMap<&str, &Entry> = before.map(Files::by_path).unwrap_or_default();
        let found = in_parallel(&listing.paths, |path| look(&root, path, known.get(path.as_str()).copied(), read))?;
        let state = listing.commit.as_ref().and_then(|commit| state(commit, &listing, &found));
        let changed = match (&listing.commit, before) {
            (None, _) => None,
            // Nothing that Git looks at is different, so it would say the same.
            (_, Some(before)) if state.is_some() && before.state == state => before.revision.changed,
            _ => Some(git::changed(&root)?),
        };
        let entries: Vec<Entry> = found
            .into_iter()
            .filter_map(|found| if let Found::File(entry) = found { Some(entry) } else { None })
            .collect();
        let revision = Revision { commit: listing.commit, changed, files: fingerprint(&entries) };
        Ok(Self { root, revision, entries, strange_paths: listing.strange, state })
    }

    fn in_commit(
        folder: &Path,
        revision: &str,
        before: Option<&Files>,
        read: &(dyn Fn(PieceId, &[u8]) + Sync),
    ) -> Result<Self> {
        let root = git::worktree(folder)?.unwrap_or_else(|| folder.to_owned());
        let commit = git::commit(&root, revision)?;
        let out = git::ask(&root, &["ls-tree", "-r", "-z", "--full-tree", &commit])?;
        let mut strange_paths = 0;
        let mut blobs: Vec<(String, String)> = Vec::new();
        for line in out.split(|byte| *byte == 0).filter(|line| !line.is_empty()) {
            // `100644 blob 1f7a7a47…\tsrc/main.rs`
            let tab = line.iter().position(|byte| *byte == b'\t').context("git ls-tree without a tab")?;
            let about = String::from_utf8_lossy(&line[..tab]).into_owned();
            let &[mode, "blob", name] = &about.split(' ').collect::<Vec<_>>()[..] else { continue };
            // A symbolic link is a blob with the name of another file.
            if mode == "120000" {
                continue;
            }
            match std::str::from_utf8(&line[tab + 1..]) {
                Ok(path) => blobs.push((path.to_owned(), name.to_owned())),
                Err(_) => strange_paths += 1,
            }
        }
        blobs.sort();
        // By what is in it and by language: a file that moved is not read again.
        let mut known: HashMap<(&str, Option<Language>), Known> = HashMap::new();
        for entry in before.into_iter().flat_map(|before| &before.entries) {
            if let Mark::Blob(name) = &entry.mark {
                known.insert((name, Language::of(&entry.path)), (entry.piece, entry.left_out));
            }
        }
        let missing: Vec<&(String, String)> =
            blobs.iter().filter(|(path, name)| !known.contains_key(&(name.as_str(), Language::of(path)))).collect();
        // Git reads one after another for each program, so there are a few of them.
        let share = missing.len().div_ceil(threads().min(4)).max(64);
        let parts: Vec<_> = missing.chunks(share).collect();
        let new = in_parallel(&parts, |part| {
            let mut objects = git::Objects::open(&root)?;
            let mut pieces = Vec::new();
            for (path, name) in part.iter() {
                let language = Language::of(path);
                let found = match objects.blob(name, LARGEST)? {
                    Some(content) => piece(&content, language, read),
                    // Git has already given a name to what is in it.
                    None => (PieceId::of(name.as_bytes(), None), Some(LeftOut::TooLarge)),
                };
                pieces.push(((name.as_str(), language), found));
            }
            Ok(pieces)
        })?;
        known.extend(new.into_iter().flatten());
        let entries: Vec<Entry> = blobs
            .iter()
            .map(|(path, name)| {
                let (piece, left_out) = known[&(name.as_str(), Language::of(path))];
                Entry { path: path.clone(), piece, left_out, mark: Mark::Blob(name.clone()) }
            })
            .collect();
        let revision = Revision { commit: Some(commit), changed: Some(0), files: fingerprint(&entries) };
        Ok(Self { root, revision, entries, strange_paths, state: None })
    }

    /// Each entry by its path.
    pub fn by_path(&self) -> HashMap<&str, &Entry> {
        self.entries.iter().map(|entry| (entry.path.as_str(), entry)).collect()
    }

    /// Writes them down, for whoever asks next.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        use std::os::unix::ffi::OsStrExt;
        let mut writer = Writer::create(path)?;
        let mut value = Vec::new();
        put_bytes(&mut value, self.root.as_os_str().as_bytes());
        put_bytes(&mut value, self.revision.commit.as_deref().unwrap_or_default().as_bytes());
        put(&mut value, self.revision.changed.map_or(0, |changed| changed + 1));
        put_bytes(&mut value, self.revision.files.as_bytes());
        put(&mut value, self.strange_paths);
        put_bytes(&mut value, self.state.as_deref().unwrap_or_default().as_bytes());
        writer.add(b"", &value)?;
        for entry in &self.entries {
            value.clear();
            put_bytes(&mut value, entry.piece.bytes());
            put(&mut value, entry.left_out.map_or(0, |why| why as u64 + 1));
            match &entry.mark {
                Mark::Fresh => put(&mut value, 0),
                Mark::Disk(numbers) => {
                    put(&mut value, 1);
                    numbers.iter().for_each(|number| put(&mut value, *number));
                }
                Mark::Blob(name) => {
                    put(&mut value, 2);
                    put_bytes(&mut value, name.as_bytes());
                }
            }
            writer.add(entry.path.as_bytes(), &value)?;
        }
        writer.finish().map(drop)
    }

    /// Reads what [`Files::save`] wrote.
    pub fn load(path: &Path) -> Result<Self, Problem> {
        use std::os::unix::ffi::OsStrExt;
        let table = Table::open(path)?;
        let mut head = None;
        let mut entries = Vec::new();
        for entry in table.entries() {
            let (key, value) = entry?;
            let mut cursor = Cursor(&value);
            let read = if key.is_empty() {
                (|| {
                    let root = PathBuf::from(std::ffi::OsStr::from_bytes(cursor.bytes()?));
                    let commit = Some(cursor.text()?).filter(|commit| !commit.is_empty()).map(str::to_owned);
                    let changed = cursor.number()?.checked_sub(1);
                    let revision = Revision { commit, changed, files: cursor.text()?.to_owned() };
                    let strange_paths = cursor.number()?;
                    let state = Some(cursor.text()?).filter(|state| !state.is_empty()).map(str::to_owned);
                    head = Some((root, revision, strange_paths, state));
                    Some(())
                })()
            } else {
                (|| {
                    let piece = PieceId::from_bytes(cursor.bytes()?)?;
                    let left_out = match cursor.number()? {
                        0 => None,
                        1 => Some(LeftOut::Binary),
                        2 => Some(LeftOut::TooLarge),
                        _ => return None,
                    };
                    let mark = match cursor.number()? {
                        0 => Mark::Fresh,
                        1 => Mark::Disk([cursor.number()?, cursor.number()?, cursor.number()?, cursor.number()?]),
                        2 => Mark::Blob(cursor.text()?.to_owned()),
                        _ => return None,
                    };
                    entries.push(Entry { path: String::from_utf8(key.clone()).ok()?, piece, left_out, mark });
                    Some(())
                })()
            };
            read.ok_or_else(|| table.damaged())?;
        }
        let (root, revision, strange_paths, state) = head.ok_or_else(|| table.damaged())?;
        Ok(Self { root, revision, entries, strange_paths, state })
    }
}

/// The paths of the files of a folder, before anybody looks at them.
struct Listing {
    paths: Vec<String>,
    commit: Option<String>,
    strange: u64,
    /// What else Git looks at to know what is changed: its index, and folders that are other repositories.
    more: Vec<u8>,
}

impl Listing {
    /// What Git has and what it would take: neither what it ignores nor what is inside of a submodule.
    ///
    /// It does not ask `git status`, which is what one would do. We do not let Git write to its index, so that nobody who
    /// commits meanwhile finds it locked, and then in a worktree that is new `status` reads every file each time.
    fn of_git(root: &Path, index: &Path) -> Result<Self> {
        let (tracked, others, commit) = std::thread::scope(|scope| {
            let tracked = scope.spawn(|| git::ask(root, &["ls-files", "-z", "--cached"]));
            let others = scope.spawn(|| git::ask(root, &["ls-files", "-z", "--others", "--exclude-standard"]));
            // Without any commit there is none, and that is no problem.
            let commit = git::commit(root, "HEAD").ok();
            (tracked.join().expect("it does not panic"), others.join().expect("it does not panic"), commit)
        });
        let index = rustix::fs::lstat(index).map(|stat| numbers(&stat)).unwrap_or_default();
        let more = index.iter().flat_map(|number| number.to_le_bytes()).collect();
        let mut listing = Self { paths: Vec::new(), commit, strange: 0, more };
        for path in tracked?.split(|byte| *byte == 0).chain(others?.split(|byte| *byte == 0)) {
            if path.ends_with(b"/") {
                // Another repository, that is not in this one.
                listing.more.extend_from_slice(path);
            } else {
                listing.add(path);
            }
        }
        // A file with a conflict is there once for each side.
        listing.paths.sort_unstable();
        listing.paths.dedup();
        Ok(listing)
    }

    /// Everything but the folders `.git` and those that say that they are a cache, as `target` and our own do.
    fn of_folder(root: &Path) -> Result<Self> {
        let mut listing = Self { paths: Vec::new(), commit: None, strange: 0, more: Vec::new() };
        let mut folders = vec![root.to_owned()];
        while let Some(folder) = folders.pop() {
            if folder != root && folder.join("CACHEDIR.TAG").is_file() {
                continue;
            }
            let inside = match std::fs::read_dir(&folder) {
                Ok(inside) => inside,
                // Gone since we saw it, or nobody lets us look: neither can be in an answer.
                Err(_) if folder != root => continue,
                Err(problem) => return Err(problem).with_context(|| folder.display().to_string()),
            };
            for entry in inside.flatten() {
                let Ok(kind) = entry.file_type() else { continue };
                if kind.is_dir() && entry.file_name() != ".git" {
                    folders.push(entry.path());
                } else if kind.is_file() {
                    use std::os::unix::ffi::OsStrExt;
                    let path = entry.path();
                    listing.add(path.strip_prefix(root).unwrap_or(&path).as_os_str().as_bytes());
                }
            }
        }
        listing.paths.sort_unstable();
        Ok(listing)
    }

    fn add(&mut self, path: &[u8]) {
        match std::str::from_utf8(path) {
            Ok("") => {}
            Ok(path) => self.paths.push(path.to_owned()),
            Err(_) => self.strange += 1,
        }
    }
}

/// What is at a path.
enum Found {
    File(Entry),
    /// A link, or something that is neither a file nor a folder: when it changed.
    Other([u64; 4]),
    /// A submodule, that can change inside without anything here showing it.
    Folder,
    Nothing,
}

/// The fingerprint of all that decides how many files are changed: the commit, the index of Git, and what is at each path.
/// Nothing if something can change without this seeing it.
fn state(commit: &str, listing: &Listing, found: &[Found]) -> Option<String> {
    let mut all = Sha256::new();
    let mut add = |bytes: &[u8]| {
        all.update((bytes.len() as u64).to_le_bytes());
        all.update(bytes);
    };
    add(commit.as_bytes());
    add(&listing.more);
    add(&listing.strange.to_le_bytes());
    for (path, found) in listing.paths.iter().zip(found) {
        let numbers = match found {
            Found::File(Entry { mark: Mark::Disk(numbers), .. }) | Found::Other(numbers) => numbers,
            Found::Nothing => &[0; 4],
            Found::File(_) | Found::Folder => return None,
        };
        add(path.as_bytes());
        numbers.iter().for_each(|number| add(&number.to_le_bytes()));
    }
    Some(lab_core::private::hex(&all.finalize()[..16]))
}

/// Looks at one path.
fn look(root: &Path, path: &str, before: Option<&Entry>, read: &(dyn Fn(PieceId, &[u8]) + Sync)) -> Result<Found> {
    let whole = root.join(path);
    let now = lab_core::clock::Clock::now(&lab_core::SystemClock).utc.as_nanosecond();
    let Ok(stat) = rustix::fs::lstat(&whole) else { return Ok(Found::Nothing) };
    let kind = rustix::fs::FileType::from_raw_mode(stat.st_mode as _);
    if !kind.is_file() {
        return Ok(if kind.is_dir() { Found::Folder } else { Found::Other(numbers(&stat)) });
    }
    if let Some(before) = before.filter(|before| before.mark == Mark::Disk(numbers(&stat))) {
        return Ok(Found::File(before.clone()));
    }
    let found = read_file(&whole, LARGEST).and_then(|content| match content {
        Some(content) => Ok(piece(&content, Language::of(path), read)),
        None => {
            let mut all = Sha256::new();
            std::io::copy(&mut std::fs::File::open(&whole)?, &mut Hashing(&mut all))?;
            Ok((PieceId::of(&all.finalize(), None), Some(LeftOut::TooLarge)))
        }
    });
    let (piece, left_out) = match found {
        Ok(found) => found,
        Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => return Ok(Found::Nothing),
        Err(problem) => return Err(problem).with_context(|| whole.display().to_string()),
    };
    // If it is written now, the clock of the disk may not move, and next time nobody would see it. So a file that has
    // just changed has no mark, and is read again.
    let settled =
        |seconds: i64, nanos: i64| i128::from(seconds) * 1_000_000_000 + i128::from(nanos) + 100_000_000 < now;
    let same = rustix::fs::lstat(&whole).is_ok_and(|after| numbers(&after) == numbers(&stat));
    let old =
        settled(stat.st_mtime as _, stat.st_mtime_nsec as _) && settled(stat.st_ctime as _, stat.st_ctime_nsec as _);
    let mark = if same && old { Mark::Disk(numbers(&stat)) } else { Mark::Fresh };
    Ok(Found::File(Entry { path: path.to_owned(), piece, left_out, mark }))
}

/// Something that is only read to know its fingerprint.
struct Hashing<'a>(&'a mut Sha256);

impl std::io::Write for Hashing<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[allow(clippy::unnecessary_cast, reason = "each system has its own types for these")]
fn numbers(stat: &Stat) -> [u64; 4] {
    let time = |seconds: i64, nanos: i64| (seconds as u64).wrapping_mul(1_000_000_000).wrapping_add(nanos as u64);
    [
        stat.st_ino as u64,
        stat.st_size as u64,
        time(stat.st_mtime as i64, stat.st_mtime_nsec as i64),
        time(stat.st_ctime as i64, stat.st_ctime_nsec as i64),
    ]
}

/// The content of a file. Nothing if it is larger than this.
pub fn read_file(path: &Path, largest: u64) -> std::io::Result<Option<Vec<u8>>> {
    let mut content = Vec::new();
    std::fs::File::open(path)?.take(largest + 1).read_to_end(&mut content)?;
    Ok((content.len() as u64 <= largest).then_some(content))
}

/// The piece of a content, and why it is not in the index if it is not.
type Known = (PieceId, Option<LeftOut>);

/// The piece of this content, and why it is not in the index if it is not. `read` hears of it if it is.
fn piece(content: &[u8], language: Option<Language>, read: &(dyn Fn(PieceId, &[u8]) + Sync)) -> Known {
    let id = PieceId::of(content, language);
    if content.contains(&0) {
        return (id, Some(LeftOut::Binary));
    }
    read(id, content);
    (id, None)
}

fn fingerprint(entries: &[Entry]) -> String {
    let mut all = Sha256::new();
    for entry in entries {
        all.update((entry.path.len() as u64).to_le_bytes());
        all.update(entry.path.as_bytes());
        all.update(entry.piece.bytes());
    }
    lab_core::private::hex(&all.finalize()[..16])
}

/// How many threads we use.
pub fn threads() -> usize {
    std::thread::available_parallelism().map_or(4, usize::from).min(8)
}

/// Does something with each of these with several threads. The answers are in the same order.
pub fn in_parallel<T: Sync, U: Send>(all: &[T], each: impl Fn(&T) -> Result<U> + Sync) -> Result<Vec<U>> {
    // So many at once that nobody waits for a number all the time.
    let step = (all.len() / 256).clamp(1, 64);
    let threads = threads().min(all.len().div_ceil(step)).max(1);
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done: Vec<(usize, Vec<U>)> = Vec::new();
        loop {
            let from = next.fetch_add(step, Ordering::Relaxed);
            let Some(some) = all.get(from..(from + step).min(all.len())).filter(|some| !some.is_empty()) else {
                return Ok(done);
            };
            done.push((from, some.iter().map(&each).collect::<Result<_>>()?));
        }
    };
    let mut parts = std::thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(work)).collect();
        let mut all: Result<Vec<_>> = work();
        for other in others {
            let more = other.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            all = all.and_then(|mut all| {
                all.extend(more?);
                Ok(all)
            });
        }
        all
    })?;
    parts.sort_unstable_by_key(|(from, _)| *from);
    Ok(parts.into_iter().flat_map(|(_, part)| part).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The files of a folder, and the paths that were read to know them.
    fn list(folder: &Path, before: Option<&Files>) -> (Files, usize) {
        let read = Mutex::new(0);
        let files =
            Files::list(&Source::Folder(folder.to_owned()), before, &|_, _| *read.lock().unwrap() += 1).unwrap();
        let read = *read.lock().unwrap();
        (files, read)
    }

    fn age(path: &Path) {
        let time = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
    }

    #[test]
    fn only_what_changed_is_read_again() {
        let home = tempfile::tempdir().unwrap();
        for name in ["a.rs", "b.rs", "sub/c.py"] {
            let path = home.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, name).unwrap();
            age(&path);
        }
        // What the disk says about a file changed right now, so it is read until that is old enough.
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let (mut files, read) = list(home.path(), None);
        assert_eq!(read, 3);
        while files.entries.iter().any(|entry| entry.mark == Mark::Fresh) {
            assert!(std::time::Instant::now() < limit, "{files:?}");
            files = list(home.path(), Some(&files)).0;
        }
        assert_eq!(list(home.path(), Some(&files)), (files.clone(), 0));

        std::fs::write(home.path().join("b.rs"), "B.RS").unwrap();
        std::fs::remove_file(home.path().join("a.rs")).unwrap();
        let (after, read) = list(home.path(), Some(&files));
        assert_eq!(read, 1);
        assert_eq!(after.entries.iter().map(|entry| &entry.path[..]).collect::<Vec<_>>(), ["b.rs", "sub/c.py"]);
        assert_ne!(after.revision.files, files.revision.files);
        assert_eq!(after.revision.commit, None);
    }

    #[test]
    fn a_list_comes_back_from_the_disk() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join("a.rs"), "fn a() {}").unwrap();
        std::fs::write(home.path().join("b"), "a\0b").unwrap();
        std::fs::File::create(home.path().join("c")).unwrap().set_len(LARGEST + 1).unwrap();
        let (mut files, _) = list(home.path(), None);
        assert_eq!(files.left_out(), (1, 1));
        files.entries[0].mark = Mark::Blob("1234".to_owned());
        files.revision.commit = Some("abc".to_owned());
        files.revision.changed = Some(0);
        files.state = Some("def".to_owned());
        let path = home.path().join("list");
        files.save(&path).unwrap();
        assert_eq!(Files::load(&path).unwrap(), files);
        std::fs::write(&path, "nothing of the kind, but long enough to have a footer").unwrap();
        assert!(matches!(Files::load(&path), Err(Problem::Damaged(_))));
    }

    #[test]
    fn a_link_is_not_followed() {
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join("a"), "x").unwrap();
        std::os::unix::fs::symlink("a", home.path().join("b")).unwrap();
        std::os::unix::fs::symlink(".", home.path().join("c")).unwrap();
        assert_eq!(list(home.path(), None).0.entries.len(), 1);
    }

    #[test]
    fn many_threads_keep_the_order() {
        let all: Vec<u32> = (0..10_000).collect();
        assert_eq!(in_parallel(&all, |one| Ok(one * 2)).unwrap(), all.iter().map(|one| one * 2).collect::<Vec<_>>());
        assert!(in_parallel(&all, |one| if *one == 777 { anyhow::bail!("no") } else { Ok(()) }).is_err());
        assert!(in_parallel(&[] as &[u32], |_| Ok(())).unwrap().is_empty());
    }
}
