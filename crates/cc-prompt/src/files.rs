//! Reading with a limit, and writing only where there was nothing.

use anyhow::{Context, Result, bail, ensure};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

/// Claude Code does not read instructions that are larger than this either.
pub const LARGEST: u64 = 4 << 20;

/// How many files a folder may have, for us to look at all of them.
pub const MOST_FILES: usize = 10_000;

/// Reads a whole file, if it is one and is not too large.
pub fn read(path: &Path, largest: u64) -> Result<Vec<u8>> {
    let about = || path.display().to_string();
    let file = std::fs::File::open(path).with_context(about)?;
    ensure!(file.metadata().with_context(about)?.is_file(), "{} is not a file", about());
    let mut bytes = Vec::new();
    file.take(largest + 1).read_to_end(&mut bytes).with_context(about)?;
    ensure!(bytes.len() as u64 <= largest, "{} has more than {largest} bytes", about());
    Ok(bytes)
}

/// Reads a whole file of text.
pub fn read_text(path: &Path) -> Result<String> {
    String::from_utf8(read(path, LARGEST)?).with_context(|| format!("{} is not text", path.display()))
}

/// Writes a file that was not there, with the folders above it.
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let about = || path.display().to_string();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| parent.display().to_string())?;
    }
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path).with_context(about)?;
    file.write_all(bytes).with_context(about)
}

/// Makes a folder to write in. If it is there it has to be empty: nobody loses anything here.
pub fn fresh_folder(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).with_context(|| path.display().to_string())?;
    let mut inside = std::fs::read_dir(path).with_context(|| path.display().to_string())?;
    ensure!(inside.next().is_none(), "{} is not empty, and nothing is written over", path.display());
    Ok(())
}

/// The files in a folder and in those inside of it, from there and in order. A link is an error: what it points to is
/// not in the folder.
pub fn all_in(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut waiting = vec![PathBuf::new()];
    while let Some(inside) = waiting.pop() {
        let here = folder.join(&inside);
        for entry in std::fs::read_dir(&here).with_context(|| here.display().to_string())? {
            let entry = entry?;
            let name = inside.join(entry.file_name());
            let kind = entry.file_type()?;
            if kind.is_dir() {
                waiting.push(name);
            } else if kind.is_file() {
                found.push(name);
            } else {
                bail!("{} is a link or something else that is not a file", folder.join(name).display());
            }
            ensure!(found.len() + waiting.len() <= MOST_FILES, "{} has too many files", folder.display());
        }
    }
    found.sort();
    Ok(found)
}

/// Whether a path that somebody wrote in a file stays inside of the folder where it belongs.
pub fn stays_inside(path: &Path) -> bool {
    path.components().next().is_some() && path.components().all(|part| matches!(part, Component::Normal(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_written_over() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a/b.md");
        write_new(&path, b"one").unwrap();
        assert!(write_new(&path, b"two").is_err());
        assert_eq!(read_text(&path).unwrap(), "one");
        assert!(fresh_folder(folder.path()).is_err());
        assert!(fresh_folder(&folder.path().join("new")).is_ok());
    }

    #[test]
    fn what_is_too_large_or_is_no_text_is_said() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("x");
        std::fs::write(&path, [0xff, 0xfe, 0xfd]).unwrap();
        assert!(read(&path, 2).unwrap_err().to_string().contains("more than 2"));
        assert_eq!(read(&path, 3).unwrap().len(), 3);
        assert!(read_text(&path).unwrap_err().to_string().contains("not text"));
        assert!(read(folder.path(), 9).is_err());
    }

    #[test]
    fn links_are_not_followed() {
        let folder = tempfile::tempdir().unwrap();
        write_new(&folder.path().join("b/two"), b"").unwrap();
        write_new(&folder.path().join("a"), b"").unwrap();
        assert_eq!(all_in(folder.path()).unwrap(), [PathBuf::from("a"), PathBuf::from("b/two")]);
        std::os::unix::fs::symlink("/etc", folder.path().join("link")).unwrap();
        assert!(all_in(folder.path()).is_err());
        assert!(stays_inside(Path::new("a/b")));
        for out in ["../a", "/a", "a/../../b", ""] {
            assert!(!stays_inside(Path::new(out)), "{out}");
        }
    }
}
