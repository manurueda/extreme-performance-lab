//! Folders: walked, copied, and taken away whole.

use anyhow::{Context, Result, bail};
use lab_core::private::sha256;
use std::fs::{self, Metadata};
use std::io::Read;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, symlink};
use std::path::{Component, Path, PathBuf};

/// A folder with more things inside than this is not a task.
const MOST_ENTRIES: usize = 1_000_000;

/// Something inside of a folder: its path from there, and what it is.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Where it is, from the folder that was walked.
    pub path: PathBuf,
    /// What it is. Links are not followed.
    pub is: Metadata,
}

/// Everything inside of a folder, always in the same order, and each folder before what it has. Links are not followed.
pub fn walk(root: &Path) -> Result<Vec<Entry>> {
    let mut found = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        let whole = root.join(&folder);
        let read = fs::read_dir(&whole).with_context(|| format!("{} cannot be read", whole.display()))?;
        let mut names = read.map(|entry| Ok(entry?.file_name())).collect::<std::io::Result<Vec<_>>>()?;
        names.sort();
        for name in names {
            let path = folder.join(name);
            let is = fs::symlink_metadata(root.join(&path))
                .with_context(|| format!("{} cannot be read", root.join(&path).display()))?;
            if is.is_dir() {
                folders.push(path.clone());
            }
            found.push(Entry { path, is });
            if found.len() > MOST_ENTRIES {
                bail!("{} has more than {MOST_ENTRIES} files", root.display());
            }
        }
    }
    Ok(found)
}

/// Whether a path stays inside of the folder that it is relative to.
pub fn inside(path: &Path) -> bool {
    path.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
}

/// Whether a link at `path`, in some folder, points to something of the same folder.
fn link_stays(path: &Path, target: &Path) -> bool {
    let mut depth = path.components().count() as i64 - 1;
    target.components().all(|part| {
        match part {
            Component::Normal(_) => depth += 1,
            Component::ParentDir => depth -= 1,
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return false,
        }
        depth >= 0
    })
}

/// Puts a copy of what is in one folder into another one, which can have things already. On a disk that can, the copies
/// share their blocks until somebody writes.
///
/// With `strict` it is for a beginning that has to be the same everywhere: a link that goes out of the folder, a
/// repository inside of it and anything that is not a file, a folder or a link are errors.
pub fn copy(from: &Path, to: &Path, strict: bool) -> Result<()> {
    fs::create_dir_all(to).with_context(|| format!("{} cannot be made", to.display()))?;
    for Entry { path, is } in walk(from)? {
        let (source, target) = (from.join(&path), to.join(&path));
        let name = path.file_name().unwrap_or_default();
        if strict && name == ".DS_Store" {
            continue;
        }
        if strict && name == ".git" {
            bail!("{} is a repository inside of a beginning: its files are enough", source.display());
        }
        let done = if is.is_dir() {
            fs::create_dir_all(&target).and_then(|()| {
                // So that we can write in it. Nobody means anything by a folder that its owner cannot change.
                fs::set_permissions(&target, PermissionsExt::from_mode(is.permissions().mode() | 0o700))
            })
        } else if is.is_symlink() {
            let points = fs::read_link(&source)?;
            if strict && !link_stays(&path, &points) {
                bail!("{} is a link to {}, out of the beginning", source.display(), points.display());
            }
            symlink(points, &target)
        } else if is.is_file() {
            fs::copy(&source, &target).and_then(|_| {
                // Whoever builds goes by the times, so they come along.
                let times = fs::FileTimes::new().set_modified(is.modified()?);
                match fs::File::open(&target)?.set_times(times) {
                    // It is only that somebody builds twice.
                    Err(problem) if problem.kind() == std::io::ErrorKind::PermissionDenied => Ok(()),
                    other => other,
                }
            })
        } else if strict {
            bail!("{} is not a file, a folder or a link", source.display());
        } else {
            Ok(())
        };
        done.with_context(|| format!("{} cannot be copied", source.display()))?;
    }
    Ok(())
}

/// The SHA-256 of a file. Nothing if there is no file there: a link is not one.
pub fn fingerprint(path: &Path) -> Option<String> {
    fs::symlink_metadata(path).ok().filter(Metadata::is_file)?;
    fs::read(path).ok().map(|bytes| sha256(&bytes))
}

/// The first bytes of a file inside of `root`, no more than `most`. Nothing if there is no file there: a link is not one,
/// and neither is what a link on the way goes to.
pub fn read_inside(root: &Path, path: &Path, most: u64) -> Option<Vec<u8>> {
    is_really_inside(root, path).then_some(())?;
    // If somebody puts a pipe there meanwhile, nobody waits for it.
    let how = libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;
    let file = fs::File::options().read(true).custom_flags(how).open(root.join(path)).ok()?;
    file.metadata().ok().filter(Metadata::is_file)?;
    let mut bytes = Vec::new();
    file.take(most).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// Puts bytes in this place, inside of `root`, whatever was there: a link in the way is taken away and never followed,
/// and a file that has two names loses only this one.
pub fn put(root: &Path, path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    if !inside(path) {
        bail!("{} is outside of the copy", path.display());
    }
    let mut folder = root.to_owned();
    for part in path.parent().unwrap_or(Path::new("")).components() {
        folder.push(part);
        if !fs::symlink_metadata(&folder).is_ok_and(|is| is.is_dir()) {
            remove(&folder)?;
            fs::create_dir(&folder).with_context(|| format!("{} cannot be made", folder.display()))?;
        }
    }
    let target = root.join(path);
    remove(&target)?;
    let written = fs::write(&target, bytes);
    written
        .and_then(|()| fs::set_permissions(&target, PermissionsExt::from_mode(mode & 0o777 | 0o600)))
        .with_context(|| format!("{} cannot be written", target.display()))
}

/// Whether something is there, and no link on the way to it goes somewhere else.
pub fn is_really_inside(root: &Path, path: &Path) -> bool {
    let mut folder = root.to_owned();
    let mut parents = path.parent().unwrap_or(Path::new("")).components();
    let real = parents.all(|part| {
        folder.push(part);
        fs::symlink_metadata(&folder).is_ok_and(|is| is.is_dir())
    });
    real && inside(path) && fs::symlink_metadata(root.join(path)).is_ok()
}

/// Takes away whatever is there. A link goes, and what it points to stays. Nothing there is fine.
pub fn remove(path: &Path) -> Result<()> {
    let Ok(is) = fs::symlink_metadata(path) else { return Ok(()) };
    if !is.is_dir() {
        return fs::remove_file(path).with_context(|| format!("{} cannot be taken away", path.display()));
    }
    if fs::remove_dir_all(path).is_ok() {
        return Ok(());
    }
    // Some tools leave folders that nobody may write in, such as the modules of Go.
    for entry in walk_folders(path) {
        let _ = fs::set_permissions(&entry, PermissionsExt::from_mode(0o700));
    }
    fs::remove_dir_all(path).with_context(|| format!("{} cannot be taken away", path.display()))
}

/// The folders under this one that can be read, once each of them can.
fn walk_folders(root: &Path) -> Vec<PathBuf> {
    let mut all = vec![root.to_owned()];
    let mut at = 0;
    while at < all.len() {
        let _ = fs::set_permissions(&all[at], PermissionsExt::from_mode(0o700));
        let inside = fs::read_dir(&all[at]).into_iter().flatten().flatten();
        all.extend(inside.filter(|one| one.file_type().is_ok_and(|is| is.is_dir())).map(|one| one.path()));
        at += 1;
    }
    all
}

/// A folder of ours that goes away, with all that it has, when nobody needs it.
#[derive(Debug)]
pub struct Scratch {
    path: PathBuf,
    keep: bool,
}

impl Scratch {
    /// A new one inside of `base`, with a name that says nothing and always has the same length: the path of a copy is
    /// part of what the model reads.
    pub fn new(base: &Path) -> Result<Self> {
        let made = tempfile::Builder::new().prefix("cc-bench-").rand_bytes(10).tempdir_in(base);
        let made = made.with_context(|| format!("nothing can be made in {}", base.display()))?.keep();
        // As the system calls it: on a Mac, `/var` is somewhere else.
        let path = made.canonicalize()?;
        Ok(Self { path, keep: false })
    }

    /// Where it is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Leaves it there when this goes, for somebody to look at it.
    pub fn keep(&mut self) {
        self.keep = true;
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.keep
            && let Err(problem) = remove(&self.path)
        {
            eprintln!("cc-bench: {problem:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_file_that_is_really_inside_is_read() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        fs::create_dir(root.join("a")).unwrap();
        fs::write(root.join("a/file"), "12345").unwrap();
        symlink("a", root.join("way")).unwrap();
        symlink("a/file", root.join("link")).unwrap();
        let read = |path: &str, most| read_inside(root, Path::new(path), most);
        assert_eq!((read("a/file", 9), read("a/file", 2)), (Some(b"12345".to_vec()), Some(b"12".to_vec())));
        for none in ["way/file", "link", "a", "nobody", "../file"] {
            assert_eq!(read(none, 9), None, "{none}");
        }
    }

    #[test]
    fn a_copy_has_the_same_files_modes_links_and_times() {
        let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (from, to) = (from.path(), to.path());
        fs::create_dir_all(from.join("a/b")).unwrap();
        fs::write(from.join("a/b/run.sh"), "echo").unwrap();
        fs::set_permissions(from.join("a/b/run.sh"), PermissionsExt::from_mode(0o755)).unwrap();
        fs::write(from.join(".DS_Store"), "junk").unwrap();
        symlink("b/run.sh", from.join("a/link")).unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        let times = fs::FileTimes::new().set_modified(old);
        fs::File::open(from.join("a/b/run.sh")).unwrap().set_times(times).unwrap();
        copy(from, to, true).unwrap();
        let names: Vec<_> = walk(to).unwrap().into_iter().map(|entry| entry.path).collect();
        assert_eq!(names, ["a", "a/b", "a/link", "a/b/run.sh"].map(PathBuf::from));
        let is = fs::metadata(to.join("a/link")).unwrap();
        assert_eq!((is.permissions().mode() & 0o777, is.modified().unwrap()), (0o755, old));
    }

    #[test]
    fn a_beginning_does_not_reach_out_of_itself() {
        for (path, target, stays) in [
            ("a/link", "../b", true),
            ("a/link", "../../b", false),
            ("link", "..", false),
            ("link", "/etc/passwd", false),
            ("a/link", "x/../../b", true),
        ] {
            assert_eq!(link_stays(Path::new(path), Path::new(target)), stays, "{path} -> {target}");
        }
        let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        symlink("../hidden", from.path().join("link")).unwrap();
        assert!(copy(from.path(), to.path(), true).unwrap_err().to_string().contains("out of the beginning"));
        assert!(!inside(Path::new("a/../../b")) && !inside(Path::new("/a")) && inside(Path::new("a/b")));
    }

    #[test]
    fn what_is_put_does_not_follow_what_somebody_left_there() {
        let (root, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (root, other) = (root.path(), other.path());
        fs::write(other.join("a.txt"), "theirs").unwrap();
        // A folder that is a link, a file that is a link, a file with two names, and a file where a folder goes.
        symlink(other, root.join("tests")).unwrap();
        symlink(other.join("a.txt"), root.join("b.txt")).unwrap();
        fs::hard_link(other.join("a.txt"), root.join("c.txt")).unwrap();
        fs::write(root.join("d"), "in the way").unwrap();
        fs::create_dir_all(root.join("e.txt/full")).unwrap();
        for path in ["tests/a.txt", "b.txt", "c.txt", "d/a.txt", "e.txt"] {
            put(root, Path::new(path), b"ours", 0o644).unwrap();
            assert_eq!(fs::read(root.join(path)).unwrap(), b"ours", "{path}");
            assert!(fs::symlink_metadata(root.join(path)).unwrap().is_file(), "{path}");
        }
        assert_eq!(fs::read(other.join("a.txt")).unwrap(), b"theirs");
        assert!(put(root, Path::new("../x"), b"ours", 0o644).is_err());
    }

    #[test]
    fn a_scratch_goes_away_even_if_nobody_may_write_in_it() {
        let base = tempfile::tempdir().unwrap();
        let scratch = Scratch::new(base.path()).unwrap();
        fs::create_dir_all(scratch.path().join("a/b")).unwrap();
        fs::write(scratch.path().join("a/b/c"), "").unwrap();
        for folder in ["a/b", "a"] {
            fs::set_permissions(scratch.path().join(folder), PermissionsExt::from_mode(0o500)).unwrap();
        }
        let path = scratch.path().to_owned();
        drop(scratch);
        assert!(!path.exists());
        let mut kept = Scratch::new(base.path()).unwrap();
        kept.keep();
        let path = kept.path().to_owned();
        drop(kept);
        assert!(path.exists());
    }
}
