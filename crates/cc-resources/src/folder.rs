//! The folder of the sockets, which is in `/tmp`, where anybody can put anything.

use anyhow::{Context, Result, bail};
use rustix::fs::{FlockOperation, flock};
use std::fs::{DirBuilder, File, OpenOptions};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

/// Where the server listens.
pub fn socket(folder: &Path) -> PathBuf {
    folder.join("resources.sock")
}

/// Makes the folder, or makes sure that the one that is there is a folder of ours that nobody else can open.
pub fn prepare(folder: &Path) -> Result<()> {
    match DirBuilder::new().mode(0o700).create(folder) {
        Err(problem) if problem.kind() != std::io::ErrorKind::AlreadyExists => {
            return Err(problem).with_context(|| format!("{}", folder.display()));
        }
        _ => {}
    }
    check(folder)
}

/// Whether it is a folder of ours that nobody else can open. Somebody else could have made it before us.
pub fn check(folder: &Path) -> Result<()> {
    // The thing itself, and not where a link leads.
    let there = std::fs::symlink_metadata(folder).with_context(|| format!("{}", folder.display()))?;
    if !there.is_dir() || there.uid() != rustix::process::geteuid().as_raw() || there.mode() & 0o077 != 0 {
        bail!("{}: it has to be a folder of yours that nobody else can open", folder.display());
    }
    Ok(())
}

/// Says that this program is the server of the folder, while the file is open. Nothing if another one is.
pub fn claim(folder: &Path) -> Result<Option<File>> {
    let path = folder.join("resources.lock");
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(&path)
        .with_context(|| format!("{}", path.display()))?;
    match flock(&file, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(Some(file)),
        Err(rustix::io::Errno::WOULDBLOCK) => Ok(None),
        Err(problem) => Err(problem).with_context(|| format!("{}", path.display())),
    }
}

/// Whether whoever is at the other end is the same user as we are.
pub fn same_user(stream: &UnixStream) -> bool {
    peer(stream) == Some(rustix::process::geteuid().as_raw())
}

#[cfg(target_os = "linux")]
fn peer(stream: &UnixStream) -> Option<u32> {
    rustix::net::sockopt::socket_peercred(stream).ok().map(|peer| peer.uid.as_raw())
}

#[cfg(target_os = "macos")]
fn peer(stream: &UnixStream) -> Option<u32> {
    let (mut user, mut group) = (0, 0);
    // SAFETY: the socket is open, and both are ours to write.
    let status = unsafe { libc::getpeereid(std::os::fd::AsRawFd::as_raw_fd(stream), &mut user, &mut group) };
    (status == 0).then_some(user)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn only_a_folder_of_ours() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("sockets");
        prepare(&folder).unwrap();
        prepare(&folder).unwrap();
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(prepare(&folder).is_err());
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
        let link = home.path().join("link");
        std::os::unix::fs::symlink(&folder, &link).unwrap();
        assert!(prepare(&link).is_err());
    }

    #[test]
    fn one_server_for_each_folder() {
        let folder = tempfile::tempdir().unwrap();
        let first = claim(folder.path()).unwrap();
        assert!(first.is_some());
        assert!(claim(folder.path()).unwrap().is_none());
        drop(first);
        assert!(claim(folder.path()).unwrap().is_some());
    }

    #[test]
    fn we_are_ourselves() {
        let (one, _other) = UnixStream::pair().unwrap();
        assert!(same_user(&one));
    }
}
