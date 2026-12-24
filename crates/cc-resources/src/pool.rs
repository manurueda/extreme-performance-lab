//! One jobserver for everybody that has a turn.
//!
//! It is the one of GNU make, in its form with a named pipe: a byte in the pipe is a processor that is free. Who wants
//! one more reads a byte, and writes it back when it is done. Each program has one processor that it never asks for,
//! which is the one of its turn. So the bytes are what is left of the machine after the turns.
//!
//! A Cargo keeps its bytes while it has work for them. When a turn begins and the bytes for it are in the hands of
//! others, there are more compilers than processors until they come back: as many as the turn has for sure, at most.
//!
//! <https://www.gnu.org/software/make/manual/html_node/POSIX-Jobserver.html>

use anyhow::{Context, Result};
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// The most that a pipe can surely hold on every system. On a Mac it is a pair of sockets with 8 KiB, and on Linux it has
/// 64 KiB, or 4 for somebody who has too many.
pub const MOST: u32 = 4096;

/// The pipe, and how many bytes should go around.
#[derive(Debug)]
pub struct Pool {
    path: PathBuf,
    pipe: File,
    /// The same pipe, open only to read, and only to count what is in it. A Mac asks both ends of a descriptor that is
    /// open to read and to write, the one to write last, and nothing ever waits there: the answer would always be 0
    /// (`fifo_ioctl` in <https://github.com/apple-oss-distributions/xnu/blob/main/bsd/miscfs/fifofs/fifo_vnops.c>).
    count: File,
    /// How many are in the pipe or in the hands of somebody, if nobody has died with one.
    around: u32,
}

impl Pool {
    /// A new pipe at this path, empty. What was there goes.
    pub fn new(path: PathBuf) -> Result<Self> {
        let failed = || format!("{}", path.display());
        match std::fs::remove_file(&path) {
            Err(problem) if problem.kind() != ErrorKind::NotFound => return Err(problem).with_context(failed),
            _ => {}
        }
        let name = std::ffi::CString::new(path.as_os_str().as_bytes()).with_context(failed)?;
        // SAFETY: the name ends in a zero.
        if unsafe { libc::mkfifo(name.as_ptr(), 0o600) } != 0 {
            return Err(std::io::Error::last_os_error()).with_context(failed);
        }
        // Open to read and to write, so that it opens at once, and never says that the other end has closed.
        let pipe = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&path)
            .with_context(failed)?;
        let count = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&path).with_context(failed)?;
        Ok(Self { path, pipe, count, around: 0 })
    }

    /// Where it is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// How many are in the pipe now.
    pub fn free(&self) -> u32 {
        rustix::io::ioctl_fionread(&self.count).ok().and_then(|count| u32::try_from(count).ok()).unwrap_or(0)
    }

    /// How many go around, if nobody has died with one.
    pub fn around(&self) -> u32 {
        self.around
    }

    /// Makes it so that `wanted` go around, and says whether they already do. What somebody has in their hands cannot be
    /// taken away: whoever calls this comes back later for it.
    ///
    /// With `idle`, nobody can have any, so what is missing is of somebody who died, and comes back.
    pub fn set(&mut self, wanted: u32, idle: bool) -> bool {
        let wanted = wanted.min(MOST);
        if idle {
            if self.around != wanted || self.free() != wanted {
                self.take(u32::MAX);
                self.around = self.give(wanted);
            }
            return self.around == wanted;
        }
        // Somebody whose turn is over can still give theirs back, when there are enough already.
        let extra = self.free().saturating_sub(wanted);
        if extra > 0 {
            let taken = self.take(extra);
            self.around = self.around.saturating_sub(taken).max(wanted.min(self.around));
        }
        if self.around < wanted {
            self.around += self.give(wanted - self.around);
        } else if self.around > wanted {
            self.around -= self.take(self.around - wanted);
        }
        self.around == wanted
    }

    fn give(&mut self, count: u32) -> u32 {
        let bytes = vec![b'|'; count as usize];
        self.pipe.write(&bytes).ok().and_then(|count| u32::try_from(count).ok()).unwrap_or(0)
    }

    /// Takes as many out as there are, `most` at most.
    fn take(&mut self, most: u32) -> u32 {
        let (mut taken, mut buffer) = (0, [0; 256]);
        while taken < most {
            let room = buffer.len().min((most - taken) as usize);
            match self.pipe.read(&mut buffer[..room]) {
                Ok(0) => break,
                Ok(count) => taken += count as u32,
                Err(problem) if problem.kind() == ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        taken
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(pool: &Pool) -> File {
        OpenOptions::new().read(true).write(true).open(pool.path()).unwrap()
    }

    #[test]
    fn what_somebody_has_is_taken_when_it_comes_back() {
        let folder = tempfile::tempdir().unwrap();
        let mut pool = Pool::new(folder.path().join("jobs")).unwrap();
        assert!(pool.set(8, true));
        assert_eq!(pool.free(), 8);
        let mut client = client(&pool);
        let mut held = [0; 5];
        client.read_exact(&mut held).unwrap();
        assert_eq!(held, [b'|'; 5]);
        // Six have to go, three are there.
        assert!(!pool.set(2, false));
        assert_eq!((pool.free(), pool.around()), (0, 5));
        client.write_all(&held[..4]).unwrap();
        assert!(pool.set(2, false));
        assert_eq!(pool.free(), 1);
        client.write_all(&held[4..]).unwrap();
        assert!(pool.set(2, false));
        assert_eq!(pool.free(), 2);
    }

    #[test]
    fn what_a_dead_one_had_comes_back_when_nobody_is_there() {
        let folder = tempfile::tempdir().unwrap();
        let mut pool = Pool::new(folder.path().join("jobs")).unwrap();
        pool.set(4, true);
        let mut dead = client(&pool);
        dead.read_exact(&mut [0; 3]).unwrap();
        drop(dead);
        // While somebody works nobody can tell who has them.
        assert!(pool.set(4, false));
        assert_eq!(pool.free(), 1);
        assert!(pool.set(4, true));
        assert_eq!(pool.free(), 4);
        // Somebody who gives more than there were does not make more processors.
        client(&pool).write_all(b"||||||").unwrap();
        pool.set(4, false);
        assert_eq!(pool.free(), 4);
    }

    #[test]
    fn it_holds_as_many_as_we_say() {
        let folder = tempfile::tempdir().unwrap();
        let mut pool = Pool::new(folder.path().join("jobs")).unwrap();
        assert!(pool.set(MOST, true));
        assert_eq!(pool.free(), MOST);
        // One byte at a time, as those who give them back do.
        let mut client = client(&pool);
        let mut held = vec![0; MOST as usize];
        client.read_exact(&mut held).unwrap();
        assert_eq!(pool.free(), 0);
        for byte in held {
            client.write_all(&[byte]).unwrap();
        }
        assert_eq!(pool.free(), MOST);
    }

    #[test]
    fn the_pipe_goes_with_it() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("jobs");
        std::fs::write(&path, "something else").unwrap();
        drop(Pool::new(path.clone()).unwrap());
        assert!(!path.exists());
    }
}
