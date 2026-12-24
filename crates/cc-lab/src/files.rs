//! Several files at once: all of them, or none.
//!
//! Everything new is written next to its place first, under another name. Only when all of it is on the disk do the
//! files change their names, one after another, and each one only if what was there is still what we saw. If one fails,
//! those before it go back. A link inside of the target is never followed.

use anyhow::{Context, Result, bail};
use lab_core::RunId;
use lab_core::folder::{Folder, Kind, names};
use std::ffi::OsString;
use std::fs::Permissions;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The largest file that we change. Nobody configures anything with more.
pub const LARGEST: u64 = 4 << 20;

/// What a file has, and who may do what with it.
#[derive(Clone, PartialEq, Eq)]
pub struct Content {
    /// Its bytes.
    pub bytes: Vec<u8>,
    /// Its permissions, such as `0o644`.
    pub mode: u32,
}

impl std::fmt::Debug for Content {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // It can have secrets, and this can end in a log.
        write!(f, "{} bytes, {:o}", self.bytes.len(), self.mode)
    }
}

/// A file that changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Swap {
    /// Where it is in the target.
    pub path: PathBuf,
    /// What has to be there. Nothing: there must not be anything.
    pub was: Option<Content>,
    /// What will be there. Nothing: it goes.
    pub becomes: Option<Content>,
}

/// It failed, and everything is as it was before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("nothing has changed")]
pub struct NothingChanged;

/// Reads all of an open file, if it is not too large.
pub fn read_open(file: std::fs::File) -> Result<Content> {
    let mode = file.metadata()?.mode() & 0o7777;
    let mut bytes = Vec::new();
    file.take(LARGEST + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LARGEST {
        bail!("it has more than {} MiB", LARGEST >> 20);
    }
    Ok(Content { bytes, mode })
}

/// What is in this place of the target. Nothing if there is no such file.
pub fn read(target: &Folder, path: &Path) -> Result<Option<Content>> {
    let said = || target.path().join(path).display().to_string();
    let (folder, name) = match target.towards(path, None) {
        Ok(found) => found,
        Err(problem) if problem.kind() == ErrorKind::NotFound => return Ok(None),
        Err(problem) => return Err(problem).with_context(|| format!("{}: a folder on the way", said())),
    };
    match folder.kind(&name).with_context(said)? {
        None => Ok(None),
        Some(Kind::File) => Ok(Some(folder.read(&name).map_err(Into::into).and_then(read_open).with_context(said)?)),
        Some(Kind::Link) => {
            bail!("{} is a link, and nobody follows it: say the folder where the file really is", said())
        }
        Some(_) => bail!("{} is not a file", said()),
    }
}

/// Changes all of them, or none, and then the error is [`NothingChanged`]. Returns the folders that had to be made.
pub fn swap_all(target: &Folder, swaps: &[Swap]) -> Result<Vec<PathBuf>> {
    swap_with(target, swaps, |_| ())
}

/// The same, and tells somebody before each file changes its name.
fn swap_with(target: &Folder, swaps: &[Swap], mut before: impl FnMut(usize)) -> Result<Vec<PathBuf>> {
    let mut work = Work { target, made: Vec::new(), fresh: Vec::new() };
    let mut done = 0;
    let result = work.prepare(swaps).and_then(|()| {
        for (at, swap) in swaps.iter().enumerate() {
            before(at);
            work.put(at, swap).with_context(|| format!("{}", target.path().join(&swap.path).display()))?;
            done = at + 1;
        }
        Ok(())
    });
    let Err(problem) = result else { return Ok(work.made) };

    let mut left = Vec::new();
    for swap in swaps[..done].iter().rev() {
        if let Err(why) = put_back(target, swap) {
            left.push(format!("{}: {why:#}", swap.path.display()));
        }
    }
    work.clean();
    if left.is_empty() {
        Err(problem.context(NothingChanged))
    } else {
        Err(problem.context(format!("these could not be brought back: {}", left.join("; "))))
    }
}

struct Work<'a> {
    target: &'a Folder,
    /// Folders that were not there.
    made: Vec<PathBuf>,
    /// For each file, where it is until its turn.
    fresh: Vec<Option<(Folder, OsString)>>,
}

impl Work<'_> {
    /// Writes everything new, with names of our own.
    fn prepare(&mut self, swaps: &[Swap]) -> Result<()> {
        for swap in swaps {
            let fresh = match &swap.becomes {
                None => None,
                Some(content) => {
                    self.note_missing(&swap.path)?;
                    let said = || self.target.path().join(&swap.path).display().to_string();
                    let (folder, _) = self.target.towards(&swap.path, Some(0o700)).with_context(said)?;
                    let name = write_fresh(&folder, content).with_context(said)?;
                    Some((folder, name))
                }
            };
            self.fresh.push(fresh);
        }
        Ok(())
    }

    /// Writes down which folders of this path are not there yet.
    fn note_missing(&mut self, path: &Path) -> Result<()> {
        let mut folder = PathBuf::new();
        let names = names(path)?;
        for name in &names[..names.len() - 1] {
            folder.push(name);
            let there = std::fs::symlink_metadata(self.target.path().join(&folder)).is_ok();
            if !there && !self.made.contains(&folder) {
                self.made.push(folder.clone());
            }
        }
        Ok(())
    }

    /// Gives one file its place.
    fn put(&mut self, at: usize, swap: &Swap) -> Result<()> {
        let fresh = self.fresh.get_mut(at).and_then(Option::take);
        let result = place(self.target, swap, fresh.as_ref());
        if result.is_err() {
            self.fresh[at] = fresh;
        }
        result
    }

    /// Takes away what we wrote and nobody uses.
    fn clean(&mut self) {
        for (folder, name) in self.fresh.drain(..).flatten() {
            let _ = folder.unlink(&name);
        }
        remove_empty(self.target, &self.made);
    }
}

/// Deletes these folders if there is nothing in them, the deepest first.
pub fn remove_empty(target: &Folder, folders: &[PathBuf]) {
    for folder in folders.iter().rev() {
        // It only deletes an empty folder, and not a link.
        let _ = std::fs::remove_dir(target.path().join(folder));
    }
}

fn write_fresh(folder: &Folder, content: &Content) -> Result<OsString> {
    let name = OsString::from(format!(".cc-lab-{}", RunId::fresh()));
    let mut file = folder.create(&name, 0o600)?;
    let written = file
        .write_all(&content.bytes)
        .and_then(|()| file.set_permissions(Permissions::from_mode(content.mode & 0o7777)))
        .and_then(|()| file.sync_all());
    if let Err(problem) = written {
        let _ = folder.unlink(&name);
        return Err(problem.into());
    }
    Ok(name)
}

/// The last look, and the change of name.
fn place(target: &Folder, swap: &Swap, fresh: Option<&(Folder, OsString)>) -> Result<()> {
    if read(target, &swap.path)? != swap.was {
        bail!("somebody changed it meanwhile");
    }
    let Some((folder, fresh)) = fresh else {
        if swap.was.is_some() {
            let (folder, name) = target.towards(&swap.path, None)?;
            folder.unlink(&name)?;
            let _ = folder.sync();
        }
        return Ok(());
    };
    let name = swap.path.file_name().unwrap_or_default();
    if swap.was.is_some() {
        folder.rename(fresh, name)?;
    } else {
        // Unlike a change of name, this fails if somebody has just made one.
        folder.also_called(fresh, name)?;
        let _ = folder.unlink(fresh);
    }
    // The file has its place already. If the disk cannot promise it yet, that is no reason to say that it has not.
    let _ = folder.sync();
    Ok(())
}

/// Undoes one that was done.
fn put_back(target: &Folder, swap: &Swap) -> Result<()> {
    let back = Swap { path: swap.path.clone(), was: swap.becomes.clone(), becomes: swap.was.clone() };
    let fresh = match &back.becomes {
        None => None,
        Some(content) => {
            let (folder, _) = target.towards(&back.path, Some(0o700))?;
            let name = write_fresh(&folder, content)?;
            Some((folder, name))
        }
    };
    let result = place(target, &back, fresh.as_ref());
    if let (Err(_), Some((folder, name))) = (&result, &fresh) {
        let _ = folder.unlink(name);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn content(text: &str, mode: u32) -> Option<Content> {
        Some(Content { bytes: text.into(), mode })
    }

    fn place_with(files: &[(&str, &str, u32)]) -> (tempfile::TempDir, Folder) {
        let place = tempfile::tempdir().unwrap();
        for (path, text, mode) in files {
            let path = place.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            std::fs::set_permissions(&path, Permissions::from_mode(*mode)).unwrap();
        }
        let folder = Folder::open(place.path()).unwrap();
        (place, folder)
    }

    /// Everything below a folder: names, words and permissions.
    fn all(folder: &Path) -> Vec<(PathBuf, String, u32)> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let mode = std::fs::symlink_metadata(&path).unwrap().mode() & 0o777;
            if path.is_dir() {
                found.push((path.clone(), "folder".to_owned(), mode));
                found.extend(all(&path));
            } else {
                found.push((path.clone(), std::fs::read_to_string(&path).unwrap(), mode));
            }
        }
        found.sort();
        found
    }

    fn three() -> Vec<Swap> {
        vec![
            Swap { path: "a".into(), was: content("one", 0o640), becomes: content("two", 0o640) },
            Swap { path: "deep/er/new".into(), was: None, becomes: content("new", 0o600) },
            Swap { path: "gone".into(), was: content("bye", 0o644), becomes: None },
            Swap { path: "last".into(), was: content("x", 0o755), becomes: content("y", 0o755) },
        ]
    }

    const BEFORE: &[(&str, &str, u32)] = &[("a", "one", 0o640), ("gone", "bye", 0o644), ("last", "x", 0o755)];

    #[test]
    fn all_of_them_change_and_keep_their_permissions() {
        let (place, target) = place_with(BEFORE);
        let made = swap_all(&target, &three()).unwrap();
        assert_eq!(made, [PathBuf::from("deep"), "deep/er".into()]);
        for swap in three() {
            assert_eq!(read(&target, &swap.path).unwrap(), swap.becomes, "{}", swap.path.display());
        }
        // Nothing of ours stays: a, deep, deep/er, deep/er/new and last.
        assert_eq!(all(place.path()).len(), 5);
    }

    #[test]
    fn if_one_fails_nothing_has_changed() {
        for fails_at in 0..4 {
            let (place, target) = place_with(BEFORE);
            let swaps = three();
            let before = all(place.path());
            let path = place.path().join(&swaps[fails_at].path);
            let problem = swap_with(&target, &swaps, |at| {
                if at == fails_at {
                    std::fs::write(&path, "somebody else").unwrap();
                }
            })
            .unwrap_err();
            assert!(format!("{problem:#}").contains("nothing has changed"), "{problem:#}");
            // What somebody else wrote is theirs and stays. The rest is as it was.
            let theirs = |all: Vec<(PathBuf, String, u32)>| -> Vec<_> {
                all.into_iter().filter(|(one, ..)| *one != path && !path.starts_with(one)).collect()
            };
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "somebody else");
            assert_eq!(theirs(all(place.path())), theirs(before), "{fails_at}");
        }
    }

    #[test]
    fn a_link_does_not_take_us_out() {
        let (place, target) = place_with(&[("in/a", "one", 0o644), ("out/a", "theirs", 0o644)]);
        let target = target.enter("in").unwrap();
        symlink(place.path().join("out"), place.path().join("in/way")).unwrap();
        symlink(place.path().join("out/a"), place.path().join("in/file")).unwrap();
        assert!(read(&target, Path::new("way/a")).is_err());
        assert!(format!("{:#}", read(&target, Path::new("file")).unwrap_err()).contains("is a link"));
        assert!(read(&target, Path::new("../out/a")).is_err());
        let swap = Swap { path: "way/b".into(), was: None, becomes: content("x", 0o600) };
        assert!(swap_all(&target, &[swap]).is_err());
        assert_eq!(std::fs::read_dir(place.path().join("out")).unwrap().count(), 1);
    }

    #[test]
    fn a_folder_that_does_not_let_us_write_stops_everything_before_it_begins() {
        if rustix::process::geteuid().is_root() {
            return; // Root can write everywhere.
        }
        let (place, target) = place_with(&[("a", "one", 0o640), ("shut/b", "x", 0o644)]);
        let shut = place.path().join("shut");
        std::fs::set_permissions(&shut, Permissions::from_mode(0o555)).unwrap();
        let swaps = [
            Swap { path: "a".into(), was: content("one", 0o640), becomes: content("two", 0o640) },
            Swap { path: "shut/b".into(), was: content("x", 0o644), becomes: content("y", 0o644) },
        ];
        assert!(swap_all(&target, &swaps).is_err());
        std::fs::set_permissions(&shut, Permissions::from_mode(0o755)).unwrap();
        assert_eq!(read(&target, Path::new("a")).unwrap(), content("one", 0o640));
        assert_eq!(std::fs::read_dir(place.path()).unwrap().count(), 2);
    }
}
