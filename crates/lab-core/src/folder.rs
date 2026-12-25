//! Files inside of a folder, without ever leaving it.
//!
//! A path is a promise about names, and somebody can put a link where a folder was. What deletes, encrypts or puts files
//! back opens the folder once and asks for everything from there, one name at a time, and a link is never followed. So a
//! link inside of a run cannot send us to somebody's home.

use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags};
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{Error, ErrorKind, Result};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

/// How many folders one inside of the other we go into. Nobody has more by accident.
pub const DEEPEST: usize = 128;

/// A folder that is open.
#[derive(Debug)]
pub struct Folder {
    fd: OwnedFd,
    path: PathBuf,
}

impl AsFd for Folder {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

/// What a name in a folder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A file.
    File,
    /// A folder.
    Folder,
    /// A link. We say that it is there, and do not look where it goes.
    Link,
    /// A socket, a pipe, a device.
    Other,
}

/// What tells whether a file is still the same one, without reading it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Mark {
    /// Its disk and its number there.
    pub file: (u64, u64),
    /// How large it is.
    pub bytes: u64,
    /// When its content changed: seconds and nanoseconds.
    pub modified: (i64, i64),
    /// When anything about it changed. Nobody can set this one by hand.
    pub changed: (i64, i64),
}

impl Mark {
    /// The mark of a file that is open.
    pub fn of(file: &File) -> Result<Self> {
        let about = file.metadata()?;
        Ok(Self {
            file: (about.dev(), about.ino()),
            bytes: about.size(),
            modified: (about.mtime(), about.mtime_nsec()),
            changed: (about.ctime(), about.ctime_nsec()),
        })
    }
}

impl std::fmt::Display for Mark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { file, bytes, modified, changed } = self;
        write!(f, "{}:{}:{bytes}:{}.{}:{}.{}", file.0, file.1, modified.0, modified.1, changed.0, changed.1)
    }
}

/// One name, and nothing that goes anywhere else.
fn plain(name: &OsStr) -> Result<&OsStr> {
    let mut parts = Path::new(name).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(one)), None) if one == name => Ok(name),
        _ => Err(Error::new(ErrorKind::InvalidInput, format!("`{}` is not the name of a file", name.display()))),
    }
}

/// The names of a path that stays inside of where it starts.
pub fn names(path: &Path) -> Result<Vec<&OsStr>> {
    let outside = || Error::new(ErrorKind::InvalidInput, format!("`{}` does not stay inside", path.display()));
    let names = path
        .components()
        .filter(|part| *part != Component::CurDir)
        .map(|part| if let Component::Normal(name) = part { Ok(name) } else { Err(outside()) })
        .collect::<Result<Vec<_>>>()?;
    if names.is_empty() || names.len() > DEEPEST { Err(outside()) } else { Ok(names) }
}

impl Folder {
    /// The folder that somebody said. This path is theirs, so its links are followed.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let fd = rustix::fs::open(&path, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty())?;
        Ok(Self { fd, path })
    }

    /// Where it was when it was opened, for messages.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// A folder in it.
    pub fn enter(&self, name: impl AsRef<OsStr>) -> Result<Self> {
        let name = plain(name.as_ref())?;
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let fd = rustix::fs::openat(&self.fd, name, flags, Mode::empty())?;
        Ok(Self { fd, path: self.path.join(name) })
    }

    /// A folder in it, that is made if it is not there. Only its owner can enter in one that is made with `0o700`.
    pub fn enter_or_make(&self, name: impl AsRef<OsStr>, mode: u32) -> Result<Self> {
        let name = plain(name.as_ref())?;
        match rustix::fs::mkdirat(&self.fd, name, permissions(mode)) {
            Ok(()) | Err(rustix::io::Errno::EXIST) => self.enter(name),
            Err(problem) => Err(problem.into()),
        }
    }

    /// The folder where the last name of a path is, and that name. With `make`, folders that are missing are made.
    pub fn towards(&self, path: &Path, make: Option<u32>) -> Result<(Self, OsString)> {
        let mut names = names(path)?;
        let last = names.pop().unwrap_or_default().to_owned();
        let mut folder = Self { fd: self.fd.try_clone()?, path: self.path.clone() };
        for name in names {
            folder = match make {
                Some(mode) => folder.enter_or_make(name, mode)?,
                None => folder.enter(name)?,
            };
        }
        Ok((folder, last))
    }

    /// Opens a file to read it. Only a file: not a link, and not a pipe that would make us wait.
    pub fn read(&self, name: impl AsRef<OsStr>) -> Result<File> {
        let name = plain(name.as_ref())?;
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let file = File::from(rustix::fs::openat(&self.fd, name, flags, Mode::empty())?);
        if file.metadata()?.is_file() {
            return Ok(file);
        }
        Err(Error::new(ErrorKind::InvalidInput, format!("`{}` is not a file", self.path.join(name).display())))
    }

    /// Makes a file that was not there.
    pub fn create(&self, name: impl AsRef<OsStr>, mode: u32) -> Result<File> {
        let flags = OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        Ok(rustix::fs::openat(&self.fd, plain(name.as_ref())?, flags, permissions(mode))?.into())
    }

    /// Makes a link that says this.
    pub fn link_to(&self, target: &Path, name: impl AsRef<OsStr>) -> Result<()> {
        Ok(rustix::fs::symlinkat(target, &self.fd, plain(name.as_ref())?)?)
    }

    /// What a link says, without following it.
    pub fn read_link(&self, name: impl AsRef<OsStr>) -> Result<PathBuf> {
        let target = rustix::fs::readlinkat(&self.fd, plain(name.as_ref())?, Vec::new())?;
        Ok(PathBuf::from(OsStr::from_bytes(target.to_bytes())))
    }

    /// What a name is. Nothing if it is not there.
    pub fn kind(&self, name: impl AsRef<OsStr>) -> Result<Option<Kind>> {
        match rustix::fs::statat(&self.fd, plain(name.as_ref())?, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(about) => Ok(Some(kind(FileType::from_raw_mode(about.st_mode)))),
            Err(rustix::io::Errno::NOENT) => Ok(None),
            Err(problem) => Err(problem.into()),
        }
    }

    /// Everything in it, by name.
    pub fn entries(&self) -> Result<Vec<(OsString, Kind)>> {
        let mut all = Vec::new();
        for entry in Dir::read_from(&self.fd)? {
            let entry = entry?;
            let name = OsStr::from_bytes(entry.file_name().to_bytes());
            if name == "." || name == ".." {
                continue;
            }
            // Some disks do not say what it is, and somebody can have taken it away meanwhile.
            let found = match entry.file_type() {
                FileType::Unknown => self.kind(name)?,
                known => Some(kind(known)),
            };
            all.extend(found.map(|kind| (name.to_owned(), kind)));
        }
        all.sort();
        Ok(all)
    }

    /// Gives a file another name in this folder. Whatever had that name goes.
    pub fn rename(&self, from: impl AsRef<OsStr>, to: impl AsRef<OsStr>) -> Result<()> {
        Ok(rustix::fs::renameat(&self.fd, plain(from.as_ref())?, &self.fd, plain(to.as_ref())?)?)
    }

    /// Gives a file a second name in this folder, and fails if somebody has it.
    pub fn also_called(&self, from: impl AsRef<OsStr>, to: impl AsRef<OsStr>) -> Result<()> {
        let (from, to) = (plain(from.as_ref())?, plain(to.as_ref())?);
        Ok(rustix::fs::linkat(&self.fd, from, &self.fd, to, AtFlags::empty())?)
    }

    /// Deletes a file, or a link and not where it goes.
    pub fn unlink(&self, name: impl AsRef<OsStr>) -> Result<()> {
        Ok(rustix::fs::unlinkat(&self.fd, plain(name.as_ref())?, AtFlags::empty())?)
    }

    /// Deletes whatever has this name, with all that is inside. What is not there is already deleted.
    pub fn remove(&self, name: impl AsRef<OsStr>) -> Result<()> {
        self.remove_down(plain(name.as_ref())?, DEEPEST)
    }

    fn remove_down(&self, name: &OsStr, deeper: usize) -> Result<()> {
        match self.kind(name)? {
            None => return Ok(()),
            Some(Kind::Folder) => {}
            Some(_) => return self.unlink(name),
        }
        let Some(deeper) = deeper.checked_sub(1) else {
            return Err(Error::other(format!("{} is too deep", self.path.join(name).display())));
        };
        let inside = self.enter(name)?;
        for (name, _) in inside.entries()? {
            inside.remove_down(&name, deeper)?;
        }
        Ok(rustix::fs::unlinkat(&self.fd, name, AtFlags::REMOVEDIR)?)
    }

    /// Waits until the names in this folder are on the disk.
    pub fn sync(&self) -> Result<()> {
        Ok(rustix::fs::fsync(&self.fd)?)
    }
}

/// Takes away whatever is at this path, which is of whoever says it. A link goes, and what it points to stays. Nothing
/// there is fine.
pub fn take_away(path: &Path) -> Result<()> {
    let Ok(is) = std::fs::symlink_metadata(path) else { return Ok(()) };
    if !is.is_dir() {
        return std::fs::remove_file(path);
    }
    if std::fs::remove_dir_all(path).is_ok() {
        return Ok(());
    }
    // Some tools leave folders that nobody may write in, such as the modules of Go.
    let mut all = vec![path.to_owned()];
    let mut at = 0;
    while at < all.len() {
        let _ = std::fs::set_permissions(&all[at], PermissionsExt::from_mode(0o700));
        let inside = std::fs::read_dir(&all[at]).into_iter().flatten().flatten();
        all.extend(inside.filter(|one| one.file_type().is_ok_and(|is| is.is_dir())).map(|one| one.path()));
        at += 1;
    }
    std::fs::remove_dir_all(path)
}

fn kind(of: FileType) -> Kind {
    match of {
        FileType::RegularFile => Kind::File,
        FileType::Directory => Kind::Folder,
        FileType::Symlink => Kind::Link,
        _ => Kind::Other,
    }
}

/// The same bits on every system: Linux keeps them in 32 bits, and a Mac in 16.
fn permissions(mode: u32) -> Mode {
    Mode::from_bits_truncate((mode & 0o777) as _)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::fs::symlink;

    #[test]
    fn a_link_is_never_followed() {
        let place = tempfile::tempdir().unwrap();
        let (inside, outside) = (place.path().join("inside"), place.path().join("outside"));
        std::fs::create_dir_all(inside.join("deep")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("precious"), "mine").unwrap();
        symlink(&outside, inside.join("deep/way-out")).unwrap();
        symlink(outside.join("precious"), inside.join("deep/file")).unwrap();

        let folder = Folder::open(&inside).unwrap();
        let deep = folder.enter("deep").unwrap();
        assert!(deep.enter("way-out").is_err());
        assert!(deep.read("file").is_err());
        assert!(folder.towards(Path::new("deep/way-out/precious"), None).is_err());
        assert!(folder.towards(Path::new("deep/way-out/new"), Some(0o700)).is_err());
        let kinds: Vec<_> = deep.entries().unwrap().into_iter().map(|(_, kind)| kind).collect();
        assert_eq!(kinds, [Kind::Link, Kind::Link]);

        folder.remove("deep").unwrap();
        assert!(!inside.join("deep").exists());
        assert_eq!(std::fs::read_to_string(outside.join("precious")).unwrap(), "mine");
        folder.remove("deep").unwrap();
    }

    #[test]
    fn only_names_that_stay_inside() {
        let place = tempfile::tempdir().unwrap();
        let folder = Folder::open(place.path()).unwrap();
        for name in ["", ".", "..", "a/b", "/etc", "a/"] {
            assert!(folder.create(name, 0o600).is_err(), "{name}");
            assert!(folder.remove(name).is_err(), "{name}");
        }
        for path in ["../a", "/a", "a/../../b", ""] {
            assert!(names(Path::new(path)).is_err(), "{path}");
        }
        assert_eq!(names(Path::new("./a//b/")).unwrap(), ["a", "b"]);
    }

    #[test]
    fn files_are_made_once_and_can_be_read() {
        let place = tempfile::tempdir().unwrap();
        let folder = Folder::open(place.path()).unwrap();
        let (deep, name) = folder.towards(Path::new("a/b/c.txt"), Some(0o700)).unwrap();
        deep.create(&name, 0o600).unwrap().write_all(b"one").unwrap();
        assert!(deep.create(&name, 0o600).is_err());
        let mut text = String::new();
        let mut file = deep.read(&name).unwrap();
        let mark = Mark::of(&file).unwrap();
        file.read_to_string(&mut text).unwrap();
        assert_eq!((text.as_str(), mark.bytes), ("one", 3));
        assert_eq!(deep.kind("c.txt").unwrap(), Some(Kind::File));
        assert_eq!(deep.kind("d.txt").unwrap(), None);
        assert!(deep.also_called("c.txt", "c.txt").is_err());
        assert!(deep.read("..").is_err());
        assert!(folder.read("a").is_err());
    }
}
