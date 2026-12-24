//! A folder of ours, that goes away with us.

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// How the names of our folders begin.
pub const PREFIX: &str = "cc-disk-";

/// A folder that is removed when this goes away. Only a program that is killed at once leaves it behind.
#[derive(Debug)]
pub struct Scratch {
    path: PathBuf,
}

impl Scratch {
    /// Makes one in there. One that is hidden is not looked at by Spotlight, and so does not disturb what is measured.
    ///
    /// It says first what others left in the same place, so that nobody wonders where the room went.
    pub fn new(inside: &Path, hidden: bool) -> io::Result<Self> {
        for old in left_behind(inside) {
            eprintln!("cc-disk: {} is of a probe that is still running or that was killed", old.display());
        }
        let point = if hidden { "." } else { "" };
        let path = inside.join(format!("{point}{PREFIX}{}", lab_core::RunId::fresh()));
        std::fs::create_dir(&path)?;
        // Whole, because a relative one stops being right for a program that works in another folder.
        Ok(Self { path: std::fs::canonicalize(&path)? })
    }

    /// Where it is.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(problem) = remove_all(&self.path)
            && problem.kind() != io::ErrorKind::NotFound
        {
            eprintln!("cc-disk: {} stays behind: {problem}", self.path.display());
        }
    }
}

/// Removes a folder of ours with all that it has, also if what was copied into it has folders that nobody may write.
pub fn remove_all(folder: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(folder) {
        Err(problem) if problem.kind() == io::ErrorKind::PermissionDenied => {}
        other => return other,
    }
    let mut waiting = vec![folder.to_owned()];
    while let Some(next) = waiting.pop() {
        std::fs::set_permissions(&next, std::fs::Permissions::from_mode(0o700))?;
        for entry in std::fs::read_dir(&next)? {
            let entry = entry?;
            // This is the kind of the entry itself, so no link takes us out of here.
            if entry.file_type()?.is_dir() {
                waiting.push(entry.path());
            }
        }
    }
    std::fs::remove_dir_all(folder)
}

/// What earlier ones left in there because somebody killed them. Nobody removes it without being asked.
pub fn left_behind(inside: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(inside).into_iter().flatten().flatten();
    let ours = |name: &str| name.strip_prefix('.').unwrap_or(name).starts_with(&format!("{PREFIX}r-"));
    entries.filter(|entry| ours(&entry.file_name().to_string_lossy())).map(|entry| entry.path()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_with_what_nobody_may_write_and_not_with_what_is_outside() {
        let root = tempfile::tempdir().unwrap();
        let outside = root.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("mine"), "mine").unwrap();
        let scratch = Scratch::new(root.path(), true).unwrap();
        let deep = scratch.path().join("deep");
        std::fs::create_dir(&deep).unwrap();
        std::fs::write(deep.join("file"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, deep.join("link")).unwrap();
        std::fs::set_permissions(&deep, std::fs::Permissions::from_mode(0o555)).unwrap();
        assert_eq!(left_behind(root.path()).len(), 1);
        drop(scratch);
        assert!(left_behind(root.path()).is_empty());
        assert_eq!(std::fs::read(outside.join("mine")).unwrap(), b"mine");
    }
}
