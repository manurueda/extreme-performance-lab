//! What a socket says when the other side has already gone.

use rustix::io::Errno;
use std::io;

/// What comes out of setting something of a socket, such as how long a read may wait, for whoever does not mind that
/// the other side has gone.
///
/// A Mac refuses to set anything then, with `EINVAL`, and Linux does not. There is nothing to wait for any more: a read
/// gives what was left and then the end, and a write fails.
pub fn unless_gone(set: io::Result<()>) -> io::Result<()> {
    match set {
        Err(problem) if cfg!(target_os = "macos") && problem.raw_os_error() == Some(Errno::INVAL.raw_os_error()) => {
            Ok(())
        }
        set => set,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    #[test]
    fn whoever_has_gone_is_still_read() {
        let (mut ours, mut theirs) = UnixStream::pair().unwrap();
        theirs.write_all(b"bye").unwrap();
        drop(theirs);
        unless_gone(ours.set_read_timeout(Some(Duration::from_secs(5)))).unwrap();
        let mut said = String::new();
        ours.read_to_string(&mut said).unwrap();
        assert_eq!(said, "bye");
        // What is wrong for another reason is still an error.
        assert!(unless_gone(ours.set_read_timeout(Some(Duration::ZERO))).is_err());
    }
}
