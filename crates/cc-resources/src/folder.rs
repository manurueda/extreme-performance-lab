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

/// Whether whoever is at the other end is the same user as we are. Nothing if nobody can say it: a Mac does not know who
/// somebody was that has gone.
pub fn same_user(stream: &UnixStream) -> Option<bool> {
    Some(peer(stream)? == rustix::process::geteuid().as_raw())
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

/// Which process listens at this socket. Nothing if nobody does, or if it cannot be known at once.
pub fn listener(socket: &Path) -> Option<u32> {
    use rustix::net::{AddressFamily, SocketAddrUnix, SocketType, connect, socket as open};
    let address = SocketAddrUnix::new(socket).ok()?;
    let ours = open(AddressFamily::UNIX, SocketType::STREAM, None).ok()?;
    rustix::io::fcntl_setfd(&ours, rustix::io::FdFlags::CLOEXEC).ok()?;
    // Whoever has a long line and serves nobody must not hold us.
    rustix::io::ioctl_fionbio(&ours, true).ok()?;
    connect(&ours, &address).ok()?;
    peer_process(&UnixStream::from(ours)).filter(|pid| *pid > 1)
}

#[cfg(target_os = "linux")]
fn peer_process(stream: &UnixStream) -> Option<u32> {
    let peer = rustix::net::sockopt::socket_peercred(stream).ok()?;
    u32::try_from(peer.pid.as_raw_pid()).ok()
}

#[cfg(target_os = "macos")]
fn peer_process(stream: &UnixStream) -> Option<u32> {
    let mut pid: libc::pid_t = 0;
    let mut size = size_of::<libc::pid_t>() as libc::socklen_t;
    let socket = std::os::fd::AsRawFd::as_raw_fd(stream);
    // SAFETY: the socket is open, and there is room for what it writes, whose size we say.
    let status =
        unsafe { libc::getsockopt(socket, libc::SOL_LOCAL, libc::LOCAL_PEERPID, (&raw mut pid).cast(), &raw mut size) };
    (status == 0).then(|| u32::try_from(pid).ok())?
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
        assert_eq!(same_user(&one), Some(true));
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.sock");
        assert_eq!(listener(&path), None);
        let listens = std::os::unix::net::UnixListener::bind(&path).unwrap();
        assert_eq!(listener(&path), Some(std::process::id()));
        drop(listens);
        assert_eq!(listener(&path), None);
    }
}
