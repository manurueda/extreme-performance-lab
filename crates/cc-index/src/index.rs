//! One index for each revision, that many programs can use and make at once.
//!
//! ```text
//! v1/packs/*.pack     pieces, by the content of the files (see `pieces`)
//! v1/lists/*.list     which files each folder or commit had, and the piece of each one (see `files`)
//! ```
//!
//! Nobody changes a file here: they are written with another name and get their own at once. So nobody needs a lock to
//! ask or to add. What a list says is only believed for files that have not been touched, and what has no piece, or has
//! a damaged one, is read again. The worst that can happen when two programs do the same is that they do it twice.

use crate::files::{self, Entry, Files, Revision, Source};
use crate::filter::Filter;
use crate::git;
use crate::pattern::{Need, Options, Pattern};
use crate::pieces::{self, Maker, Pack, Piece, PieceId};
use crate::symbols::{Kind, VERSION};
use crate::table::Problem;
use anyhow::{Context, Result};
use lab_core::RunId;
use lab_core::private::sha256;
use serde::Serialize;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// So much text goes into one pack at most, so that a large repository does not have to be in memory at once.
const PACK: usize = 64 * 1024 * 1024;
/// With more packs than this, the small ones are put together.
const MANY: usize = 32;
/// What is a small pack.
const SMALL: u64 = 8 * 1024 * 1024;
/// How many times we begin again when somebody writes to the files that we read.
const TRIES: usize = 6;
/// The most that comes in one page.
pub const LARGEST_PAGE: usize = 1000;
/// A line above this is cut, around what was looked for.
const LONGEST_LINE: usize = 400;

/// A file is not what it was when we listed it.
#[derive(Debug, thiserror::Error)]
#[error("{0} changed while we were reading")]
struct Changed(String);

/// Where the pieces and the lists are.
#[derive(Debug, Clone)]
pub struct Store {
    folder: PathBuf,
}

/// What opening a revision took.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Built {
    /// How many files it has.
    pub files: u64,
    /// How many contents were new, and have a piece since now.
    pub indexed: u64,
    /// How many files were already in the index.
    pub reused: u64,
    /// How many files are not in it because they are no text.
    pub binary: u64,
    /// How many are not in it because they are too large.
    pub too_large: u64,
    /// How many have a path that is no UTF-8.
    pub strange_paths: u64,
    /// How many files of ours were damaged. They are made again.
    pub damaged: u64,
    /// How long it took.
    pub took_ms: f64,
}

/// What was thrown away and what is left.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Cleaned {
    /// Folders and commits that nobody has asked about for a while, or that are not there any more.
    pub lists_removed: u64,
    /// Pieces of files that nobody has.
    pub pieces_removed: u64,
    /// Pieces that stay.
    pub pieces: u64,
    /// How large the packs were.
    pub bytes_before: u64,
    /// How large they are.
    pub bytes: u64,
}

impl Store {
    /// The one in this folder.
    pub fn open(folder: &Path) -> Result<Self> {
        let store = Self { folder: folder.join(VERSION) };
        for part in ["packs", "lists"] {
            use std::os::unix::fs::DirBuilderExt;
            let part = store.folder.join(part);
            // What is here comes from the code of somebody.
            let made = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&part);
            made.with_context(|| part.display().to_string())?;
        }
        // https://bford.info/cachedir/: programs that make copies leave it out, and so do we when we look for files.
        let tag = store.folder.join("CACHEDIR.TAG");
        if !tag.exists() {
            let _ = std::fs::write(tag, "Signature: 8a477f597d28d172789f06886806bc55\n# Made by cc-index.\n");
        }
        Ok(store)
    }

    /// The one of a lab.
    pub fn of(lab: &lab_core::lab::Lab) -> Result<Self> {
        Self::open(&lab.data().join("index"))
    }

    fn all(&self, part: &str) -> Result<Vec<PathBuf>> {
        let folder = self.folder.join(part);
        let mut all = Vec::new();
        for entry in std::fs::read_dir(&folder).with_context(|| folder.display().to_string())? {
            let path = entry?.path();
            // Whatever has another ending is still being written.
            if path.extension().is_some_and(|end| end == "pack" || end == "list") {
                all.push(path);
            }
        }
        all.sort();
        Ok(all)
    }

    /// Writes a file somewhere else, and then gives it its name at once.
    fn write<T, E>(&self, part: &str, name: &str, write: impl FnOnce(&Path) -> Result<T, E>) -> Result<(PathBuf, T)>
    where
        anyhow::Error: From<E>,
    {
        let folder = self.folder.join(part);
        let fresh = folder.join(format!("{}-{}.new", RunId::fresh(), std::process::id()));
        let path = folder.join(name);
        let done = write(&fresh).map_err(anyhow::Error::from).and_then(|value| {
            std::fs::rename(&fresh, &path).with_context(|| path.display().to_string())?;
            Ok(value)
        });
        if done.is_err() {
            let _ = std::fs::remove_file(&fresh);
        }
        Ok((path, done?))
    }

    fn add(&self, pieces: Vec<Piece>) -> Result<Arc<Pack>> {
        let name = format!("{}-{}.pack", RunId::fresh(), std::process::id());
        let (path, _) = self.write("packs", &name, |path| pieces::write(path, pieces))?;
        Ok(Arc::new(Pack::open(&path)?))
    }

    /// Every pack that there is. Those that are open already are not opened again, and damaged ones go.
    fn packs(&self, open: &[Arc<Pack>]) -> Result<(Vec<Arc<Pack>>, u64)> {
        let mut damaged = 0;
        for _ in 0..TRIES {
            let mut packs = Vec::new();
            let mut again = false;
            for path in self.all("packs")? {
                if let Some(pack) = open.iter().find(|pack| pack.path() == path) {
                    packs.push(pack.clone());
                    continue;
                }
                match Pack::open(&path) {
                    Ok(pack) => packs.push(Arc::new(pack)),
                    Err(Problem::Damaged(path)) => {
                        damaged += 1;
                        remove(&path)?;
                    }
                    // Somebody has just put packs together, and there is another one with what it had.
                    Err(Problem::Io(_, problem)) if problem.kind() == std::io::ErrorKind::NotFound => again = true,
                    Err(problem) => return Err(problem.into()),
                }
            }
            if !again {
                return Ok((packs, damaged));
            }
        }
        // What is missing is made again.
        Ok((open.to_vec(), damaged))
    }

    /// The file with the list of a source, and what it says if somebody wants to know.
    fn list(&self, source: &Source, read: bool) -> Result<(PathBuf, Option<Files>, u64)> {
        use std::os::unix::ffi::OsStrExt;
        let short = |bytes: &[u8]| sha256(bytes)[..24].to_owned();
        let (folder, commit) = match source {
            Source::Folder(folder) => (folder, None),
            Source::Commit(folder, revision) => (folder, Some(git::commit(folder, revision)?)),
        };
        let root = match git::worktree(folder)? {
            Some(root) => root,
            None => std::fs::canonicalize(folder).with_context(|| folder.display().to_string())?,
        };
        let whose = short(root.as_os_str().as_bytes());
        let path = self.folder.join("lists").join(match &commit {
            None => format!("{whose}.list"),
            Some(commit) => format!("{whose}-{commit}.list"),
        });
        if !read {
            return Ok((path, None, 0));
        }
        let mut damaged = 0;
        let mut load = |path: &Path| match Files::load(path) {
            Ok(files) => Ok(Some(files)),
            Err(Problem::Damaged(path)) => {
                damaged += 1;
                remove(&path)?;
                Ok(None)
            }
            Err(Problem::Io(_, problem)) if problem.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(problem) => Err(anyhow::Error::from(problem)),
        };
        let mut files = load(&path)?;
        if files.is_none() && commit.is_some() {
            // The last commit that somebody asked about has nearly all the blobs that this one has.
            let others = self.all("lists")?.into_iter().filter(|path| {
                path.file_name().is_some_and(|name| name.to_string_lossy().starts_with(&format!("{whose}-")))
            });
            if let Some(last) = others.max_by_key(|path| modified(path)) {
                files = load(&last)?;
            }
        }
        Ok((path, files, damaged))
    }

    /// The files of a source as they are now, with a piece for each one.
    pub fn view(&self, source: &Source, before: Option<&View>) -> Result<View> {
        let started = Instant::now();
        let (path, kept, mut damaged) = self.list(source, before.is_none())?;
        let known = before.map(|before| &before.files).or(kept.as_ref());
        let (mut packs, more) = self.packs(before.map(|before| &before.packs[..]).unwrap_or_default())?;
        damaged += more;
        let mut indexed = 0;
        let mut trusted = known.cloned();
        for _ in 0..TRIES {
            // What a list knows is of no use if its piece is not there any more.
            if let Some(trusted) = &mut trusted {
                trusted.entries.retain(|entry| {
                    entry.left_out.is_some() || packs.iter().any(|pack| pack.number(&entry.piece).is_some())
                });
            }
            let adding = Adding { store: self, packs: &packs, now: Mutex::default() };
            let files = Files::list(source, trusted.as_ref(), &|id, content| adding.add(id, content))?;
            let now = adding.now.into_inner().unwrap_or_else(PoisonError::into_inner);
            indexed += now.seen.len() as u64;
            packs.extend(now.packs.into_iter().collect::<Result<Vec<_>>>()?);
            if !now.pieces.is_empty() {
                packs.push(self.add(now.pieces)?);
            }
            let Some(places) = places(&files, &packs) else {
                // It can only be a file that nobody read, because its mark was right and its piece was there. Somebody
                // else has just thrown away the pack.
                trusted = Some(files);
                continue;
            };
            if known != Some(&files) || !path.exists() {
                let name = path.file_name().context("a list has a name")?.to_string_lossy().into_owned();
                self.write("lists", &name, |path| files.save(path))?;
            } else if modified(&path).elapsed().is_ok_and(|old| old > Duration::from_secs(3600)) {
                // So that whoever cleans sees that it is in use.
                let _ =
                    std::fs::File::options().append(true).open(&path).map(|file| file.set_modified(SystemTime::now()));
            }
            let (binary, too_large) = files.left_out();
            let count = files.entries.len() as u64;
            let built = Built {
                files: count,
                indexed,
                reused: (count - binary - too_large).saturating_sub(indexed),
                binary,
                too_large,
                strange_paths: files.strange_paths,
                damaged,
                took_ms: started.elapsed().as_secs_f64() * 1000.0,
            };
            let view = View { source: source.clone(), files, packs, places, built };
            self.tidy(&view.packs);
            return Ok(view);
        }
        anyhow::bail!("somebody goes on throwing away what we write in {}", self.folder.display())
    }

    /// Puts small packs together when there are many. If it cannot, everything goes on as it was.
    fn tidy(&self, packs: &[Arc<Pack>]) {
        let small: Vec<&Pack> = packs.iter().map(|pack| &**pack).filter(|pack| pack.bytes() < SMALL).collect();
        if packs.len() <= MANY || small.len() < 2 {
            return;
        }
        let Ok(Some(_lock)) = self.lock() else { return };
        let _ = self.replace(&small, |_| true);
    }

    /// Only one program at a time throws packs away. Nothing if there is one already.
    fn lock(&self) -> Result<Option<std::fs::File>> {
        let path = self.folder.join("clean.lock");
        let file = std::fs::File::options().create(true).append(true).open(&path)?;
        match rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => Ok(Some(file)),
            Err(rustix::io::Errno::WOULDBLOCK) => Ok(None),
            Err(problem) => Err(problem).with_context(|| path.display().to_string()),
        }
    }

    /// One pack in place of several, with what `keep` wants of them.
    fn replace(&self, packs: &[&Pack], keep: impl Fn(&PieceId) -> bool) -> Result<(usize, u64)> {
        let name = format!("{}-{}.pack", RunId::fresh(), std::process::id());
        let (_, done) = self.write("packs", &name, |path| pieces::merge(packs, path, keep))?;
        // The new one is there before the others go, so whoever looks finds one or the other.
        for pack in packs {
            remove(pack.path())?;
        }
        Ok(done)
    }

    /// Throws away what belongs to folders that are not there any more, or that nobody has asked about in this time.
    pub fn clean(&self, unused_for: Duration) -> Result<Cleaned> {
        let _lock = self.lock()?.context("another program is cleaning this index")?;
        let mut cleaned = Cleaned::default();
        let mut used: HashSet<PieceId> = HashSet::new();
        for path in self.all("lists")? {
            let old = modified(&path).elapsed().is_ok_and(|age| age > unused_for);
            match Files::load(&path) {
                Ok(files) if !old && files.root.is_dir() => used.extend(files.entries.iter().map(|entry| entry.piece)),
                Ok(_) | Err(Problem::Damaged(_)) => {
                    remove(&path)?;
                    cleaned.lists_removed += 1;
                }
                Err(Problem::Io(_, problem)) if problem.kind() == std::io::ErrorKind::NotFound => {}
                Err(problem) => return Err(problem.into()),
            }
        }
        let (packs, _) = self.packs(&[])?;
        let packs: Vec<&Pack> = packs.iter().map(|pack| &**pack).collect();
        let all: HashSet<&PieceId> = packs.iter().flat_map(|pack| pack.ids()).collect();
        cleaned.bytes_before = packs.iter().map(|pack| pack.bytes()).sum();
        cleaned.pieces = all.iter().filter(|id| used.contains(**id)).count() as u64;
        cleaned.pieces_removed = all.len() as u64 - cleaned.pieces;
        cleaned.bytes = cleaned.bytes_before;
        if packs.len() > 1 || cleaned.pieces_removed > 0 {
            match self.replace(&packs, |id| used.contains(id)) {
                Ok((_, bytes)) => cleaned.bytes = bytes,
                Err(problem) => match problem.downcast_ref::<Problem>() {
                    Some(Problem::Damaged(path)) if path.starts_with(&self.folder) => {
                        remove(path)?;
                        return Err(problem.context("it is gone, and will be made again; clean once more"));
                    }
                    _ => return Err(problem),
                },
            }
        }
        // What a program left when somebody stopped it.
        for part in ["packs", "lists"] {
            for entry in std::fs::read_dir(self.folder.join(part))?.flatten() {
                let path = entry.path();
                let left = path.extension().is_some_and(|end| end == "new");
                if left && modified(&path).elapsed().is_ok_and(|age| age > Duration::from_secs(3600)) {
                    remove(&path)?;
                }
            }
        }
        Ok(cleaned)
    }
}

fn modified(path: &Path) -> SystemTime {
    std::fs::metadata(path).and_then(|about| about.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

fn remove(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(problem) if problem.kind() != std::io::ErrorKind::NotFound => {
            Err(problem).with_context(|| path.display().to_string())
        }
        _ => Ok(()),
    }
}

/// Takes contents from many threads and makes packs of what is new.
struct Adding<'a> {
    store: &'a Store,
    packs: &'a [Arc<Pack>],
    now: Mutex<Now>,
}

#[derive(Default)]
struct Now {
    seen: HashSet<PieceId>,
    pieces: Vec<Piece>,
    bytes: usize,
    packs: Vec<Result<Arc<Pack>>>,
}

impl Adding<'_> {
    fn add(&self, id: PieceId, content: &[u8]) {
        thread_local! {
            static MAKER: RefCell<Maker> = RefCell::default();
        }
        if self.packs.iter().any(|pack| pack.number(&id).is_some()) || !self.lock().seen.insert(id) {
            return;
        }
        let piece = MAKER.with_borrow_mut(|maker| maker.make(id, content));
        let mut now = self.lock();
        now.pieces.push(piece);
        now.bytes += content.len();
        if now.bytes >= PACK {
            now.bytes = 0;
            let pieces = std::mem::take(&mut now.pieces);
            drop(now);
            let pack = self.store.add(pieces);
            self.lock().packs.push(pack);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Which files have each piece of each pack. Nothing if a file has none.
type Places = Vec<HashMap<u32, Vec<usize>>>;

fn places(files: &Files, packs: &[Arc<Pack>]) -> Option<Places> {
    let mut places: Places = vec![HashMap::new(); packs.len()];
    for (at, entry) in files.entries.iter().enumerate().filter(|(_, entry)| entry.left_out.is_none()) {
        let found = packs.iter().enumerate().find_map(|(pack, one)| Some((pack, one.number(&entry.piece)?)));
        let (pack, number) = found?;
        places[pack].entry(number).or_default().push(at);
    }
    Some(places)
}

/// A page of a long answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    /// How many to say, up to [`LARGEST_PAGE`].
    pub limit: usize,
    /// How many to leave out at the beginning.
    pub offset: usize,
}

impl Default for Page {
    fn default() -> Self {
        Self { limit: 100, offset: 0 }
    }
}

/// An answer, and what it is about.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Answer<T> {
    /// Which code this is true of.
    pub revision: Revision,
    /// What was found, in this page. By path, and then by line.
    pub found: Vec<T>,
    /// How many there are in all the pages.
    pub total: usize,
    /// Where the next page begins. Nothing if this is the last one.
    pub next: Option<usize>,
    /// How many files nobody looked into, because they are no text or too large.
    pub left_out: u64,
}

/// A line where something matches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Match {
    /// The file, from the root.
    pub path: String,
    /// The line, from 1.
    pub line: u64,
    /// The byte in the line where it begins, from 1.
    pub column: u64,
    /// The line. If it is very long, what is around the match.
    pub text: String,
}

/// A place where a name is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Symbol {
    /// The name.
    pub name: String,
    /// What it is there.
    pub kind: Kind,
    /// Whether it is defined there.
    pub definition: bool,
    /// The file, from the root.
    pub path: String,
    /// The line, from 1.
    pub line: u64,
    /// The byte in the line, from 1.
    pub column: u64,
    /// The last line of what is defined.
    pub end_line: u64,
    /// What it is inside of, such as `Parser::next`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub inside: String,
    /// The line.
    pub text: String,
}

/// How a name has to be to be the one that somebody means.
#[derive(Debug, Clone)]
pub enum Name {
    /// Exactly this.
    Is(String),
    /// It begins like this.
    Begins(String),
    /// This expression matches in it.
    Matches(regex::Regex),
}

/// The files of a source at one moment, and all that the index knows about them.
#[derive(Debug)]
pub struct View {
    source: Source,
    files: Files,
    packs: Vec<Arc<Pack>>,
    places: Places,
    built: Built,
}

impl View {
    /// Which code this is.
    pub fn revision(&self) -> &Revision {
        &self.files.revision
    }

    /// Where it is.
    pub fn root(&self) -> &Path {
        &self.files.root
    }

    /// What opening it took.
    pub fn built(&self) -> &Built {
        &self.built
    }

    /// Its files.
    pub fn files(&self) -> &[Entry] {
        &self.files.entries
    }

    /// Which files can have what a pattern needs, in order.
    pub fn candidates(&self, need: &Need) -> Result<Vec<usize>> {
        let mut all = Vec::new();
        for (pack, places) in self.packs.iter().zip(&self.places).filter(|(_, places)| !places.is_empty()) {
            match with(pack, need)? {
                None => all.extend(places.values().flatten()),
                Some(numbers) => {
                    all.extend(numbers.iter().filter_map(|number| places.get(number)).flatten());
                }
            }
        }
        all.sort_unstable();
        Ok(all)
    }

    /// Every line where a pattern matches.
    pub fn search(&self, pattern: &Pattern, filter: &Filter, page: Page) -> Result<Answer<Match>> {
        let mut candidates = self.candidates(pattern.need())?;
        candidates.retain(|at| filter.takes(&self.files.entries[*at].path));
        let page = Page { limit: page.limit.clamp(1, LARGEST_PAGE), offset: page.offset };
        let enough = page.offset.saturating_add(page.limit);
        let found = self.read(&candidates, |at, content| {
            let mut count = 0;
            let mut first = Vec::new();
            pattern.lines(content, |line| {
                if count < enough {
                    first.push((at, line.number, line.column as u64 + 1));
                }
                count += 1;
                true
            });
            (count, first)
        })?;
        let total = found.iter().map(|(count, _)| count).sum();
        let mut places = Vec::new();
        let mut skipped = 0;
        for (count, first) in found {
            if skipped + count > page.offset && places.len() < page.limit {
                let from = page.offset.saturating_sub(skipped);
                places.extend(first.into_iter().skip(from).take(page.limit - places.len()));
            }
            skipped += count;
        }
        let texts = self.texts(&places)?;
        let found = places
            .into_iter()
            .zip(texts)
            .map(|((at, line, column), text)| Match { path: self.files.entries[at].path.clone(), line, column, text })
            .collect();
        Ok(self.answer(found, total, page))
    }

    /// Every definition of a name, or every use of it, or both.
    pub fn symbols(
        &self,
        name: &Name,
        definitions: bool,
        uses: bool,
        kinds: &[Kind],
        filter: &Filter,
        page: Page,
    ) -> Result<Answer<Symbol>> {
        let mut names: Vec<(usize, String)> = Vec::new();
        for at in 0..self.packs.len() {
            if self.places[at].is_empty() {
                continue;
            }
            let mut all = |prefix: &str, takes: &dyn Fn(&str) -> bool| {
                self.packs[at].defined(prefix, |name, _| {
                    if takes(name) {
                        names.push((at, name.to_owned()));
                    }
                    Ok(true)
                })
            };
            match name {
                Name::Is(name) => names.push((at, name.clone())),
                Name::Begins(prefix) => all(prefix, &|_| true)?,
                Name::Matches(regex) => all("", &|name| regex.is_match(name))?,
            }
        }
        if uses && !matches!(name, Name::Is(_)) {
            // The use of something can be in a pack where nobody defines it.
            let once: HashSet<String> = names.drain(..).map(|(_, name)| name).collect();
            names = (0..self.packs.len()).flat_map(|at| once.iter().map(move |name| (at, name.clone()))).collect();
        }
        let mut found = Vec::new();
        for (at, name) in names {
            for definitions in [true, false].into_iter().filter(|is| if *is { definitions } else { uses }) {
                for (number, all) in self.packs[at].named(&name, definitions)? {
                    let files = self.places[at].get(&number).map(Vec::as_slice).unwrap_or_default();
                    for file in files.iter().filter(|file| filter.takes(&self.files.entries[**file].path)) {
                        let some = all.iter().filter(|one| kinds.is_empty() || kinds.contains(&one.kind));
                        found.extend(some.map(|one| (*file, name.clone(), one.clone())));
                    }
                }
            }
        }
        found.sort_unstable_by_key(|(file, _, one)| (*file, one.line, one.column));
        let page = Page { limit: page.limit.clamp(1, LARGEST_PAGE), offset: page.offset };
        let total = found.len();
        let found: Vec<_> = found.into_iter().skip(page.offset).take(page.limit).collect();
        let places: Vec<_> =
            found.iter().map(|(file, _, one)| (*file, u64::from(one.line), u64::from(one.column))).collect();
        let texts = self.texts(&places)?;
        let found = found.into_iter().zip(texts).map(|((file, name, one), text)| Symbol {
            name,
            kind: one.kind,
            definition: one.definition,
            path: self.files.entries[file].path.clone(),
            line: one.line.into(),
            column: one.column.into(),
            end_line: one.end_line.into(),
            inside: one.inside,
            text,
        });
        Ok(self.answer(found.collect(), total, page))
    }

    fn answer<T>(&self, found: Vec<T>, total: usize, page: Page) -> Answer<T> {
        let next = page.offset + found.len();
        let (binary, too_large) = self.files.left_out();
        Answer {
            revision: self.files.revision.clone(),
            next: (!found.is_empty() && next < total).then_some(next),
            found,
            total,
            left_out: binary + too_large,
        }
    }

    /// The lines at these places, which are in the order of the files.
    fn texts(&self, places: &[(usize, u64, u64)]) -> Result<Vec<String>> {
        let groups: Vec<&[(usize, u64, u64)]> = places.chunk_by(|a, b| a.0 == b.0).collect();
        let files: Vec<usize> = groups.iter().map(|group| group[0].0).collect();
        let by_file: HashMap<usize, &[(usize, u64, u64)]> = files.iter().copied().zip(groups).collect();
        let texts = self.read(&files, |at, content| {
            let mut lines = content.split(|byte| *byte == b'\n');
            let mut next = 1;
            let mut last: &[u8] = b"";
            by_file[&at]
                .iter()
                .map(|(_, line, column)| {
                    if *line >= next {
                        last = lines.nth((line - next) as usize).unwrap_or_default();
                        next = line + 1;
                    }
                    around(last, *column as usize - 1)
                })
                .collect::<Vec<_>>()
        })?;
        Ok(texts.into_iter().flatten().collect())
    }

    /// Does something with the content of each of these files, which is what the index thinks that it is, or an error.
    pub fn read<T: Send>(&self, files: &[usize], each: impl Fn(usize, &[u8]) -> T + Sync) -> Result<Vec<T>> {
        let checked = |at: usize, content: Option<Vec<u8>>| {
            let entry = &self.files.entries[at];
            let content = content.filter(|content| PieceId::of(content, entry.piece.language()) == entry.piece);
            let content = content.ok_or_else(|| Changed(entry.path.clone()))?;
            anyhow::Ok(each(at, &content))
        };
        match &self.source {
            Source::Folder(_) => files::in_parallel(files, |at| {
                let path = self.files.root.join(&self.files.entries[*at].path);
                checked(*at, files::read_file(&path, files::LARGEST).ok().flatten())
            }),
            Source::Commit(..) => {
                let parts: Vec<_> = files.chunks(files.len().div_ceil(files::threads().min(4)).max(16)).collect();
                let parts = files::in_parallel(&parts, |part| {
                    let mut objects = git::Objects::open(&self.files.root)?;
                    let one = |at: &usize| match &self.files.entries[*at].mark {
                        files::Mark::Blob(name) => checked(*at, objects.blob(name, files::LARGEST)?),
                        _ => anyhow::bail!("a file of a commit has the name of its blob"),
                    };
                    part.iter().map(one).collect::<Result<Vec<_>>>()
                })?;
                Ok(parts.into_iter().flatten().collect())
            }
        }
    }

    /// The pieces that the packs have for these files, to look at them whole.
    pub(crate) fn pieces(&self) -> Result<HashMap<PieceId, Piece>> {
        let mut all = HashMap::new();
        for (pack, places) in self.packs.iter().zip(&self.places) {
            let numbers = pack.all()?.into_iter();
            all.extend(numbers.filter(|(id, _)| pack.number(id).is_some_and(|number| places.contains_key(&number))));
        }
        Ok(all)
    }
}

/// The pieces of a pack that have what is needed, in order. Nothing means all of them.
fn with(pack: &Pack, need: &Need) -> Result<Option<Vec<u32>>, Problem> {
    Ok(match need {
        Need::Nothing => None,
        Need::Three(three) => Some(pack.with(*three)?),
        Need::All(all) => {
            let mut left: Option<Vec<u32>> = None;
            for one in all {
                if let Some(some) = with(pack, one)? {
                    left = Some(match left {
                        None => some,
                        Some(left) => left.into_iter().filter(|number| some.binary_search(number).is_ok()).collect(),
                    });
                }
                if left.as_ref().is_some_and(Vec::is_empty) {
                    break;
                }
            }
            left
        }
        Need::Any(any) => {
            let mut together = Vec::new();
            for one in any {
                match with(pack, one)? {
                    None => return Ok(None),
                    Some(some) => together.extend(some),
                }
            }
            together.sort_unstable();
            together.dedup();
            Some(together)
        }
    })
}

/// A line, or what is around this byte of a very long one.
fn around(line: &[u8], column: usize) -> String {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    if line.len() <= LONGEST_LINE {
        return String::from_utf8_lossy(line).into_owned();
    }
    let from = column.saturating_sub(LONGEST_LINE / 4).min(line.len() - LONGEST_LINE);
    let to = from + LONGEST_LINE;
    // Not in the middle of a character.
    let starts = |at: usize| line.get(at).is_none_or(|byte| byte & 0xc0 != 0x80);
    let from = (from..to).find(|at| starts(*at)).unwrap_or(from);
    let to = (from..=to).rfind(|at| starts(*at)).unwrap_or(to);
    let (before, after) = (if from > 0 { "…" } else { "" }, if to < line.len() { "…" } else { "" });
    format!("{before}{}{after}", String::from_utf8_lossy(&line[from..to]))
}

/// An index of one source, that is brought up to date before every answer.
#[derive(Debug)]
pub struct Index {
    store: Store,
    source: Source,
    last: Mutex<Option<Arc<View>>>,
}

impl Index {
    /// Of this source, with the pieces of this store.
    pub fn new(store: Store, source: Source) -> Self {
        Self { store, source, last: Mutex::new(None) }
    }

    /// The files as they are now.
    pub fn view(&self) -> Result<Arc<View>> {
        let before = self.last.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let view = Arc::new(self.store.view(&self.source, before.as_deref())?);
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(view.clone());
        Ok(view)
    }

    /// Asks something about the files as they are now. If they change meanwhile, or if something of ours is damaged, it
    /// begins again.
    pub fn ask<T>(&self, question: impl Fn(&View) -> Result<T>) -> Result<T> {
        let mut tries = 0;
        loop {
            let problem = match question(&*self.view()?) {
                Ok(answer) => return Ok(answer),
                Err(problem) => problem,
            };
            tries += 1;
            if tries == TRIES {
                return Err(problem);
            }
            if let Some(Problem::Damaged(path)) = problem.downcast_ref::<Problem>() {
                if !path.starts_with(&self.store.folder) {
                    return Err(problem);
                }
                remove(path)?;
                *self.last.lock().unwrap_or_else(PoisonError::into_inner) = None;
            } else if problem.downcast_ref::<Changed>().is_none() {
                return Err(problem);
            }
        }
    }

    /// Every line where something matches.
    pub fn search(&self, text: &str, options: &Options, filter: &Filter, page: Page) -> Result<Answer<Match>> {
        let pattern = Pattern::new(text, options)?;
        self.ask(|view| view.search(&pattern, filter, page))
    }

    /// Every definition of a name.
    pub fn definitions(&self, name: &Name, kinds: &[Kind], filter: &Filter, page: Page) -> Result<Answer<Symbol>> {
        self.ask(|view| view.symbols(name, true, false, kinds, filter, page))
    }

    /// Every use of a name, and its definitions too if somebody wants them.
    pub fn references(
        &self,
        name: &str,
        with_definitions: bool,
        kinds: &[Kind],
        filter: &Filter,
        page: Page,
    ) -> Result<Answer<Symbol>> {
        let name = Name::Is(name.to_owned());
        self.ask(|view| view.symbols(&name, with_definitions, true, kinds, filter, page))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_line_is_cut_around_what_matters() {
        assert_eq!(around(b"short\r", 2), "short");
        let line = format!("{}needle{}", "é".repeat(500), "x".repeat(500));
        let cut = around(line.as_bytes(), 1000);
        assert!(cut.starts_with("…é") && cut.ends_with("x…") && cut.contains("needle"), "{cut}");
        assert!(cut.len() <= LONGEST_LINE + 6);
        assert!(around(line.as_bytes(), 0).starts_with('é'));
        assert!(around(line.as_bytes(), line.len()).ends_with('x'));
    }
}
