//! Puts a page in its file, and never in the folder that was read.

use anyhow::{Context as _, Result, anyhow, bail};
use lab_core::Error;
use std::collections::HashSet;
use std::io::{self, ErrorKind};
use std::os::unix::fs::MetadataExt as _;
use std::path::{Component, Path, PathBuf};

/// Writes it whole or not at all. The folder of the sessions is only read, so nothing goes in there.
pub fn write(file: &Path, html: &str, sessions: &Path) -> Result<()> {
    // A link to a folder would be replaced by the page, and it can be the one to the sessions.
    if file.is_dir() {
        bail!("the page could not be written: there is a folder with that name");
    }
    if inside(file, sessions).context("the place of the page could not be looked at")? {
        bail!(
            "the page would be in the folder of the sessions, and that one is only read: say another place with --out"
        );
    }
    lab_core::jsonl::replace(file, html.as_bytes())
        .map_err(|problem| anyhow!("the page could not be written: {}", why(&problem)))
}

/// Whether a file would be in the folder of the sessions, or in that of a project that is a link to another place.
fn inside(file: &Path, sessions: &Path) -> io::Result<bool> {
    let projects = std::fs::read_dir(sessions)?.filter_map(|entry| which(&entry.ok()?.path()));
    let ours: HashSet<_> = projects.chain(which(sessions)).collect();
    let folder = folder_of(file)?;
    Ok(folder.ancestors().filter_map(which).any(|one| ours.contains(&one)))
}

/// Which folder this is for the system, however it is written.
fn which(folder: &Path) -> Option<(u64, u64)> {
    let about = std::fs::metadata(folder).ok()?;
    about.is_dir().then(|| (about.dev(), about.ino()))
}

/// The real folder of a file that may not be there yet, nor its folder: without links, and without `..`.
fn folder_of(file: &Path) -> io::Result<PathBuf> {
    let whole = std::path::absolute(file)?;
    let mut folder = PathBuf::new();
    for part in whole.parent().unwrap_or(&whole).components() {
        if part == Component::ParentDir {
            folder.pop();
            continue;
        }
        folder.push(part);
        // What is not there yet is no link.
        if let Ok(real) = folder.canonicalize() {
            folder = real;
        }
    }
    Ok(folder)
}

/// Says what went wrong without the words of the system, that have the path.
fn why(problem: &Error) -> &'static str {
    let Error::File { source, .. } = problem else {
        return "the system could not do it";
    };
    match source.kind() {
        ErrorKind::PermissionDenied => "the system does not allow it",
        ErrorKind::IsADirectory => "there is a folder with that name",
        ErrorKind::NotADirectory | ErrorKind::AlreadyExists => "a file is where its folder should be",
        ErrorKind::StorageFull => "the disk is full",
        ErrorKind::ReadOnlyFilesystem => "that disk can only be read",
        _ => "the system could not do it",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::create_dir_all;
    use std::os::unix::fs::symlink;

    #[test]
    fn nothing_goes_into_the_folder_of_the_sessions_however_somebody_says_it() {
        let top = tempfile::tempdir().unwrap();
        let top = top.path();
        let sessions = top.join("projects");
        create_dir_all(sessions.join("one/deep")).unwrap();
        create_dir_all(top.join("elsewhere")).unwrap();
        create_dir_all(top.join("projects-of-mine")).unwrap();
        symlink(&sessions, top.join("link")).unwrap();
        symlink(sessions.join("one"), top.join("elsewhere/inner")).unwrap();
        symlink(top.join("elsewhere"), sessions.join("two")).unwrap();
        for file in [
            "projects/page.html",
            "projects/one/deep/page.html",
            "projects/new/deeper/page.html",
            "link/page.html",
            "link/new/page.html",
            "elsewhere/../projects/page.html",
            "new/../projects/page.html",
            "elsewhere/inner/page.html",
            // The files of a project are here.
            "elsewhere/page.html",
            "./projects/./page.html",
        ] {
            assert!(inside(&top.join(file), &sessions).unwrap(), "{file}");
            // By another name it is still that folder.
            assert!(inside(&top.join(file), &top.join("link")).unwrap(), "{file}");
        }
        for file in ["page.html", "projects-of-mine/page.html", "projects/../page.html", "new/page.html", "projects"] {
            assert!(!inside(&top.join(file), &sessions).unwrap(), "{file}");
        }
    }
}
