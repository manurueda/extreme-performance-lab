//! Copying a folder: by sharing its blocks where the volume can, or byte by byte.
//!
//! A clone shares nothing but blocks: whoever writes into one of the two changes only that one. What it does not do is
//! to isolate anything else, such as a repository of Git that both belong to.

use crate::volume::{cannot_clone, clone_file};
use anyhow::Context as _;
use rustix::fs::{AtFlags, CWD, Timespec, Timestamps, utimensat};
use serde::Serialize;
use std::fs::{File, Metadata, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// How to copy the files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Sharing blocks, or not at all.
    Clone,
    /// Sharing blocks where it is possible, and byte by byte where not.
    CloneOrCopy,
    /// Byte by byte.
    Copy,
}

/// What was copied.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Copied {
    /// Files that share their blocks with the ones they come from.
    pub cloned: u64,
    /// Files that were copied byte by byte.
    pub copied: u64,
    /// Folders.
    pub folders: u64,
    /// Symbolic links, that say the same as before.
    pub links: u64,
    /// Sockets, pipes and devices, that are left out.
    pub left_out: u64,
    /// How large the files are together.
    pub bytes: u64,
}

/// Copies a folder to a place where there is nothing yet. Permissions and times stay, and links are not followed. If it
/// fails, whatever it made is removed.
pub fn copy(from: &Path, to: &Path, how: How) -> anyhow::Result<Copied> {
    // Only what we made ourselves is ours to remove.
    make_folder(to).with_context(|| format!("making {}", to.display()))?;
    let copied = fill(from, to, how);
    if copied.is_err() {
        let _ = crate::scratch::remove_all(to);
    }
    copied
}

fn make_folder(path: &Path) -> io::Result<()> {
    // Nobody else looks inside until it has the permissions of the one that it comes from.
    std::fs::DirBuilder::new().mode(0o700).create(path)
}

fn fill(from: &Path, to: &Path, how: How) -> anyhow::Result<Copied> {
    let mut done = Copied::default();
    // Folders wait for what they have inside, because writing into them changes their time.
    let mut folders = vec![(from.to_owned(), to.to_owned())];
    let mut at = 0;
    let mut clones = how != How::Copy;
    while at < folders.len() {
        let (source, target) = folders[at].clone();
        at += 1;
        let reading = || format!("reading {}", source.display());
        for entry in std::fs::read_dir(&source).with_context(reading)? {
            anyhow::ensure!(!crate::stop::asked(), "copying was stopped");
            let entry = entry.with_context(reading)?;
            let (one, other) = (entry.path(), target.join(entry.file_name()));
            let failed = || format!("copying {}", one.display());
            let facts = entry.metadata().with_context(failed)?;
            let kind = facts.file_type();
            if kind.is_dir() {
                make_folder(&other).with_context(failed)?;
                folders.push((one, other));
            } else if kind.is_symlink() {
                let says = std::fs::read_link(&one).with_context(failed)?;
                std::os::unix::fs::symlink(says, &other).with_context(failed)?;
                set_times(&other, &facts).with_context(failed)?;
                done.links += 1;
            } else if kind.is_file() {
                let mut cloned = false;
                if clones {
                    match clone_file(&one, &other) {
                        Ok(()) => cloned = true,
                        Err(problem) if how == How::CloneOrCopy && cannot_clone(problem) => {
                            // One that points into another volume says it of itself alone, and this is not that case:
                            // everything in here is on one volume or on none that we may enter. So it is not asked again.
                            clones = false;
                        }
                        Err(problem) => return Err(problem).with_context(failed),
                    }
                }
                if !cloned {
                    copy_bytes(&one, &other).with_context(failed)?;
                }
                // A Mac brings these with the clone, and Linux does not.
                if !cloned || cfg!(not(target_os = "macos")) {
                    std::fs::set_permissions(&other, Permissions::from_mode(facts.mode() & 0o7777))
                        .with_context(failed)?;
                    set_times(&other, &facts).with_context(failed)?;
                }
                *if cloned { &mut done.cloned } else { &mut done.copied } += 1;
                done.bytes += facts.len();
            } else {
                done.left_out += 1;
            }
        }
    }
    done.folders = folders.len() as u64;
    for (source, target) in folders.iter().rev() {
        let failed = || format!("finishing {}", target.display());
        let facts = std::fs::symlink_metadata(source).with_context(failed)?;
        std::fs::set_permissions(target, Permissions::from_mode(facts.mode() & 0o7777)).with_context(failed)?;
        set_times(target, &facts).with_context(failed)?;
    }
    Ok(done)
}

/// Reads and writes, and does not leave it to the system, which might share the blocks without saying so.
fn copy_bytes(from: &Path, to: &Path) -> io::Result<()> {
    let mut source = File::open(from)?;
    let mut target = OpenOptions::new().write(true).create_new(true).mode(0o600).open(to)?;
    let mut piece = vec![0; 256 << 10];
    loop {
        match source.read(&mut piece)? {
            0 => return Ok(()),
            size => target.write_all(&piece[..size])?,
        }
        if crate::stop::asked() {
            return Err(io::ErrorKind::Interrupted.into());
        }
    }
}

fn set_times(path: &Path, facts: &Metadata) -> io::Result<()> {
    let times = Timestamps {
        last_access: Timespec { tv_sec: facts.atime(), tv_nsec: facts.atime_nsec() as _ },
        last_modification: Timespec { tv_sec: facts.mtime(), tv_nsec: facts.mtime_nsec() as _ },
    };
    Ok(utimensat(CWD, path, &times, AtFlags::SYMLINK_NOFOLLOW)?)
}

/// What a folder looks like: the names, sizes and times of all that it has, and which links leave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    /// A fingerprint of names, sizes and times. The contents are not read.
    pub print: String,
    /// The links that say where something is from the root of the disk, and what they say.
    pub whole_links: Vec<(PathBuf, PathBuf)>,
    /// How much room its files take, as `du` says.
    pub room: u64,
}

/// Looks at a whole folder without reading what is in its files.
pub fn look(folder: &Path) -> anyhow::Result<Look> {
    let mut all = Vec::new();
    let (mut whole_links, mut room) = (Vec::new(), 0);
    let mut waiting = vec![folder.to_owned()];
    while let Some(next) = waiting.pop() {
        for entry in std::fs::read_dir(&next).with_context(|| format!("reading {}", next.display()))? {
            anyhow::ensure!(!crate::stop::asked(), "looking was stopped");
            let path = entry?.path();
            let facts = std::fs::symlink_metadata(&path).with_context(|| format!("looking at {}", path.display()))?;
            room += facts.blocks() * 512;
            if facts.is_symlink() {
                let says = std::fs::read_link(&path)?;
                if says.is_absolute() {
                    whole_links.push((path.clone(), says));
                }
            }
            let name = path.strip_prefix(folder).unwrap_or(&path).to_string_lossy().into_owned();
            // The size of a folder is how its volume keeps it, and says nothing of what it has.
            let size = if facts.is_dir() { 0 } else { facts.len() };
            all.push(format!("{name}\0{}\0{size}\0{}.{}", facts.mode(), facts.mtime(), facts.mtime_nsec()));
            if facts.is_dir() {
                waiting.push(path);
            }
        }
    }
    all.sort_unstable();
    Ok(Look { print: lab_core::private::sha256(all.join("\n").as_bytes()), whole_links, room })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder with one of each thing that a folder can have.
    fn sample(root: &Path) -> PathBuf {
        let folder = root.join("from");
        std::fs::create_dir_all(folder.join("deep/empty")).unwrap();
        std::fs::write(folder.join("deep/large"), vec![3; 300_000]).unwrap();
        std::fs::write(folder.join("nothing"), "").unwrap();
        std::fs::write(folder.join("program"), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(folder.join("program"), Permissions::from_mode(0o751)).unwrap();
        std::fs::write(folder.join("deep/read only"), "x").unwrap();
        std::fs::set_permissions(folder.join("deep/read only"), Permissions::from_mode(0o444)).unwrap();
        std::os::unix::fs::symlink("deep/large", folder.join("link")).unwrap();
        std::os::unix::fs::symlink("nowhere", folder.join("broken")).unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(folder.join("socket")).unwrap();
        let old = Timestamps {
            last_access: Timespec { tv_sec: 1_000_000_000, tv_nsec: 0 },
            last_modification: Timespec { tv_sec: 1_000_000_000, tv_nsec: 123_456_789 },
        };
        for name in ["program", "deep/large", "deep/empty", "link", "deep"] {
            utimensat(CWD, folder.join(name), &old, AtFlags::SYMLINK_NOFOLLOW).unwrap();
        }
        folder
    }

    #[test]
    fn a_copy_is_the_same_to_whoever_looks() {
        let root = tempfile::tempdir().unwrap();
        let from = sample(root.path());
        for (name, how) in [("one", How::Copy), ("two", How::CloneOrCopy)] {
            let to = root.path().join(name);
            let copied = copy(&from, &to, how).unwrap();
            assert_eq!((copied.cloned + copied.copied, copied.folders, copied.links, copied.left_out), (4, 3, 2, 1));
            assert_eq!(copied.bytes, 300_011);
            assert!(how == How::CloneOrCopy || copied.cloned == 0);
            assert!(!to.join("socket").exists());
            std::fs::remove_file(from.join("socket")).unwrap();
            assert_eq!(look(&to).unwrap().print, look(&from).unwrap().print);
            assert_eq!(std::fs::read(to.join("deep/large")).unwrap(), vec![3; 300_000]);
            assert_eq!(std::fs::read_link(to.join("broken")).unwrap(), Path::new("nowhere"));
            // They only look the same: what is written into one is not in the other.
            std::fs::write(to.join("deep/large"), "other").unwrap();
            assert_eq!(std::fs::metadata(from.join("deep/large")).unwrap().len(), 300_000);
            let _ = std::os::unix::net::UnixListener::bind(from.join("socket")).unwrap();
        }
    }

    #[test]
    fn what_is_there_is_not_touched_and_what_fails_leaves_nothing() {
        let root = tempfile::tempdir().unwrap();
        let from = sample(root.path());
        let there = root.path().join("there");
        std::fs::create_dir(&there).unwrap();
        std::fs::write(there.join("mine"), "mine").unwrap();
        assert!(copy(&from, &there, How::Copy).is_err());
        assert_eq!(std::fs::read(there.join("mine")).unwrap(), b"mine");
        assert!(copy(&root.path().join("missing"), &root.path().join("new"), How::Copy).is_err());
        assert!(!root.path().join("new").exists());
    }

    #[test]
    fn a_look_sees_every_change() {
        let root = tempfile::tempdir().unwrap();
        let folder = sample(root.path());
        let before = look(&folder).unwrap();
        assert_eq!(before, look(&folder).unwrap());
        assert!(before.room >= 300_000 && before.whole_links.is_empty());
        std::os::unix::fs::symlink("/etc/hosts", folder.join("deep/out")).unwrap();
        let after = look(&folder).unwrap();
        assert_ne!(before.print, after.print);
        assert_eq!(after.whole_links, [(folder.join("deep/out"), PathBuf::from("/etc/hosts"))]);
    }
}
