//! The files that a command reads: which ones, and what is in them.

use anyhow::{Context, Result, bail};
use globset::{Glob, GlobBuilder, GlobSet, GlobSetBuilder};
use lab_core::folder::{DEEPEST, Folder, Kind, Mark};
use lab_core::private::hex;
use rustix::fs::{Mode, OFlags};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// More files than this are a mistake in a pattern.
const MOST: usize = 1_000_000;

/// Which files. `src/**/*.rs` is a pattern, `src` is everything in that folder, and `!src/old/**` takes some out.
#[derive(Debug)]
pub struct Patterns {
    /// As they were written.
    pub said: Vec<String>,
    /// What each of them that puts files in matches.
    takes: Vec<(usize, GlobSet)>,
    leaves: GlobSet,
}

/// A file that a command reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    /// Its path from the folder of the command.
    pub path: String,
    /// The SHA-256 of its content. For a link, of the file where it goes.
    pub sha: String,
    /// How large it is.
    pub bytes: u64,
    /// Whether it is a program.
    pub executable: bool,
    /// What the link says, if it is one.
    pub link: Option<String>,
    /// To see whether somebody touches it while the command runs.
    pub mark: Mark,
}

/// The files of some patterns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// By path.
    pub files: Vec<Input>,
    /// Patterns that no file has. Often a mistake.
    pub empty: Vec<String>,
}

fn glob(text: &str) -> Result<Glob> {
    GlobBuilder::new(text)
        .literal_separator(true)
        .backslash_escape(true)
        .build()
        .with_context(|| format!("`{text}` is not a pattern"))
}

impl Patterns {
    /// Reads them. They are from the folder of the command, and do not leave it.
    pub fn new(said: &[String]) -> Result<Self> {
        let mut takes = Vec::new();
        let mut leaves = GlobSetBuilder::new();
        for (at, text) in said.iter().enumerate() {
            let (out, path) = match text.strip_prefix('!') {
                Some(rest) => (true, rest),
                None => (false, text.as_str()),
            };
            let path = path.trim_start_matches("./").trim_end_matches('/');
            if path.is_empty() || path.starts_with('/') || path.split('/').any(|part| part == "..") {
                bail!("`{text}` does not stay in the folder of the command: start it further up");
            }
            if out {
                leaves.add(glob(path)?).add(glob(&format!("{path}/**"))?);
            } else {
                let mut set = GlobSetBuilder::new();
                // `.` is this folder, and so everything.
                let path = if path == "." { "**" } else { path };
                set.add(glob(path)?).add(glob(&format!("{path}/**"))?);
                takes.push((at, set.build()?));
            }
        }
        Ok(Self { said: said.to_vec(), takes, leaves: leaves.build()? })
    }

    /// Whether a file is one of them.
    pub fn takes(&self, path: &str) -> bool {
        !self.leaves.is_match(path) && self.takes.iter().any(|(_, set)| set.is_match(path))
    }

    /// Finds them and reads them all, also those that Git does not know. What is inside of `.git` is never one.
    pub fn read(&self, folder: &Path) -> Result<Found> {
        let mut paths = Vec::new();
        let mut used = vec![false; self.said.len()];
        if !self.takes.is_empty() {
            let root = Folder::open(folder).with_context(|| folder.display().to_string())?;
            self.walk(&root, "", &mut paths, &mut used, DEEPEST)?;
        }
        let empty = self.takes.iter().filter(|(at, _)| !used[*at]).map(|(at, _)| self.said[*at].clone()).collect();
        let files = in_parallel(&paths, |path: &String| read(folder, path))?;
        Ok(Found { files, empty })
    }

    fn walk(&self, at: &Folder, path: &str, all: &mut Vec<String>, used: &mut [bool], deeper: usize) -> Result<()> {
        let Some(deeper) = deeper.checked_sub(1) else { bail!("{} is too deep", at.path().display()) };
        for (name, kind) in at.entries().with_context(|| at.path().display().to_string())? {
            if name == ".git" {
                continue;
            }
            let Some(name) = name.to_str() else {
                bail!("{} has a name that is not text", at.path().join(name).display())
            };
            let path = if path.is_empty() { name.to_owned() } else { format!("{path}/{name}") };
            if self.leaves.is_match(&path) {
                continue;
            }
            match kind {
                // Nobody opens a folder where no pattern can have anything.
                Kind::Folder if self.could_be_in(&path) => {
                    let inside = at.enter(name).with_context(|| format!("{path} in {}", at.path().display()))?;
                    self.walk(&inside, &path, all, used, deeper)?;
                }
                Kind::File | Kind::Link => {
                    let mut taken = false;
                    for (at, set) in &self.takes {
                        if set.is_match(&path) {
                            used[*at] = true;
                            taken = true;
                        }
                    }
                    if taken {
                        all.push(path);
                    }
                    if all.len() > MOST {
                        bail!("there are more than {MOST} files: leave some out with `!folder/**`");
                    }
                }
                Kind::Folder | Kind::Other => {}
            }
        }
        Ok(())
    }

    /// Whether the plain beginning of some pattern goes through this folder, or stops before it.
    fn could_be_in(&self, folder: &str) -> bool {
        self.takes.iter().any(|(at, _)| {
            let said = self.said[*at].trim_start_matches("./").trim_end_matches('/');
            let mut plain =
                said.split('/').take_while(|part| !part.contains(['*', '?', '[', '{', '\\']) && *part != ".");
            folder.split('/').all(|part| plain.next().is_none_or(|one| one == part))
        })
    }
}

/// Reads one file of a folder, and looks that nobody changes it meanwhile.
pub fn read(folder: &Path, path: &str) -> Result<Input> {
    let full = folder.join(path);
    let context = || full.display().to_string();
    let link = match std::fs::read_link(&full) {
        Ok(target) => {
            if full.is_dir() {
                bail!("{path} is a link to a folder: name what is inside, or leave it out with `!{path}`");
            }
            Some(target.to_string_lossy().into_owned())
        }
        Err(_) => None,
    };
    let mut file = match open(&full) {
        Ok(file) => file,
        Err(problem) if link.is_some() && problem.kind() == std::io::ErrorKind::NotFound => {
            bail!("{path} is a link to nothing: leave it out with `!{path}`")
        }
        Err(problem) => return Err(problem).with_context(context),
    };
    let about = file.metadata().with_context(context)?;
    if !about.is_file() {
        bail!("{path} is not a file");
    }
    let mark = Mark::of(&file).with_context(context)?;
    let (sha, bytes) = copy(&mut file, &mut std::io::sink()).with_context(context)?;
    if Mark::of(&file).with_context(context)? != mark {
        bail!("{path} is changing: somebody writes in it");
    }
    Ok(Input { path: path.to_owned(), sha, bytes, executable: executable(&about), link, mark })
}

/// Opens a file without waiting for whoever is at the other end of a pipe.
fn open(path: &Path) -> std::io::Result<File> {
    Ok(rustix::fs::open(path, OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC, Mode::empty())?.into())
}

/// Whether its owner can run it.
pub(crate) fn executable(about: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    about.permissions().mode() & 0o100 != 0
}

/// Copies everything, and says its SHA-256 and how much it was.
pub fn copy(from: &mut impl Read, to: &mut impl Write) -> std::io::Result<(String, u64)> {
    let (mut hash, mut bytes, mut piece) = (Sha256::new(), 0, vec![0; 1 << 17]);
    loop {
        let read = match from.read(&mut piece) {
            Ok(0) => return Ok((hex(&hash.finalize()), bytes)),
            Ok(read) => read,
            Err(problem) if problem.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(problem) => return Err(problem),
        };
        hash.update(&piece[..read]);
        to.write_all(&piece[..read])?;
        bytes += read as u64;
    }
}

/// The SHA-256 of one file, following links, for a program or a configuration.
pub fn sha_of(path: &Path) -> Result<String> {
    let mut file = open(path).with_context(|| path.display().to_string())?;
    if !file.metadata()?.is_file() {
        bail!("{} is not a file", path.display());
    }
    Ok(copy(&mut file, &mut std::io::sink()).with_context(|| path.display().to_string())?.0)
}

/// Does the same with all of them on every processor, and keeps the order.
pub(crate) fn in_parallel<T: Sync, U: Send>(all: &[T], each: impl Fn(&T) -> Result<U> + Sync) -> Result<Vec<U>> {
    let many = std::thread::available_parallelism().map_or(1, usize::from).min(all.len().div_ceil(8)).max(1);
    if many == 1 {
        return all.iter().map(each).collect();
    }
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        while let Some((at, one)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|at| Some((at, all.get(at)?))) {
            let result = each(one);
            let failed = result.is_err();
            done.push((at, result));
            if failed {
                next.store(all.len(), Ordering::Relaxed);
            }
        }
        done
    };
    let mut done: Vec<_> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..many).map(|_| scope.spawn(work)).collect();
        let join = |thread: std::thread::ScopedJoinHandle<'_, _>| {
            thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        };
        threads.into_iter().flat_map(join).collect()
    });
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, result)| result).collect()
}

/// A path of an output: from the folder of the command, and inside of it.
pub fn output(said: &str) -> Result<String> {
    let path = PathBuf::from(said);
    let names = lab_core::folder::names(&path)
        .with_context(|| format!("the output `{said}` has to be inside of the folder of the command"))?;
    let names = names.into_iter().map(|name| name.to_str().context("the name of an output is not text"));
    let names = names.collect::<Result<Vec<_>>>()?;
    if names[0] == ".git" {
        bail!("`{said}` belongs to Git, and is not an output");
    }
    Ok(names.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(folder: &Path, said: &[&str]) -> Result<Found> {
        Patterns::new(&said.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>())?.read(folder)
    }

    fn names(folder: &Path, said: &[&str]) -> Vec<String> {
        found(folder, said).unwrap().files.into_iter().map(|file| file.path).collect()
    }

    fn place(files: &[&str]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for file in files {
            let path = folder.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, file).unwrap();
        }
        folder
    }

    #[test]
    fn patterns_take_and_leave() {
        let place =
            place(&["a.rs", "src/b.rs", "src/deep/c.rs", "src/d.txt", "target/x.rs", ".git/HEAD", "src/.git/y.rs"]);
        let at = place.path();
        assert_eq!(names(at, &["src/**/*.rs"]), ["src/b.rs", "src/deep/c.rs"]);
        assert_eq!(names(at, &["*.rs"]), ["a.rs"]);
        assert_eq!(names(at, &["src/"]), ["src/b.rs", "src/d.txt", "src/deep/c.rs"]);
        assert_eq!(names(at, &["**", "!target", "!src/deep/**"]), ["a.rs", "src/b.rs", "src/d.txt"]);
        assert_eq!(names(at, &["."]).len(), 5);
        assert_eq!(names(at, &["./src/*.{rs,txt}"]), ["src/b.rs", "src/d.txt"]);
        assert_eq!(found(at, &["src", "sorce/**"]).unwrap().empty, ["sorce/**"]);
        for wrong in ["../a", "/etc/passwd", "src/../../a", "", "!"] {
            assert!(found(at, &[wrong]).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_link_is_what_it_says_and_what_is_there() {
        let place = place(&["real", "folder/x"]);
        let at = place.path();
        std::os::unix::fs::symlink("real", at.join("link")).unwrap();
        let file = &found(at, &["link"]).unwrap().files[0];
        assert_eq!(
            (file.link.as_deref(), file.sha.as_str()),
            (Some("real"), sha_of(&at.join("real")).unwrap().as_str())
        );
        std::os::unix::fs::symlink("folder", at.join("way")).unwrap();
        assert!(found(at, &["way"]).unwrap_err().to_string().contains("link to a folder"));
        std::os::unix::fs::symlink("nothing", at.join("lost")).unwrap();
        assert!(found(at, &["lost"]).unwrap_err().to_string().contains("link to nothing"));
    }

    #[test]
    fn many_files_come_back_in_order() {
        let names_in: Vec<_> = (0..300).map(|at| format!("d{}/f{at:03}", at % 7)).collect();
        let place = place(&names_in.iter().map(String::as_str).collect::<Vec<_>>());
        let all = found(place.path(), &["**"]).unwrap().files;
        assert_eq!(all.len(), 300);
        for file in &all {
            assert_eq!(file.sha, lab_core::private::sha256(file.path.as_bytes()));
        }
        assert!(all.is_sorted_by_key(|file| file.path.clone()));
    }

    #[test]
    fn outputs_stay_inside() {
        assert_eq!(output("./out//x/").unwrap(), "out/x");
        for wrong in ["", ".", "..", "/x", "a/../../b", ".git/config"] {
            assert!(output(wrong).is_err(), "{wrong}");
        }
    }
}
