//! What can be measured. Each one gives a [`Measure`](lab_core::measure::Measure) for each thing that it looked at, as
//! soon as it has it.

pub mod keys;
pub mod latency;
pub mod mux;
pub mod render;
pub mod scale;
pub mod shells;
pub mod terminals;
pub(crate) mod watch;
pub mod windows;

pub use render::DIFFERENT;

use crate::Size;
use crate::pty::Session;
use crate::screen::Screen;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// A program of this computer, if it is installed where programs are looked for.
pub fn installed(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let folders = std::env::var_os("PATH")?;
    std::env::split_paths(&folders)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(name))
        .find(|path| path.metadata().is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0))
}

/// This program, to start it again inside of something.
pub(crate) fn ourselves() -> io::Result<PathBuf> {
    std::env::current_exe()
}

/// A folder of ours for sockets and what goes with them. Its name is short, because the path of a socket cannot have more
/// than 104 bytes on a Mac. It goes away when it is let go.
pub(crate) fn short_folder() -> io::Result<tempfile::TempDir> {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::Builder::new().prefix("cc-term-").rand_bytes(8).tempdir_in("/tmp")?;
    std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o700))?;
    Ok(folder)
}

/// Writes something for a program that we start, only for its eyes.
pub(crate) fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    lab_core::jsonl::replace(path, bytes).map_err(io::Error::other)
}

/// Takes from a command what would tell its program that it is inside of something else.
pub(crate) fn as_if_alone(command: &mut Command) -> &mut Command {
    for name in ["TMUX", "TMUX_PANE", "ZELLIJ", "ZELLIJ_SESSION_NAME", "ZELLIJ_PANE_ID", "STY"] {
        command.env_remove(name);
    }
    command.env("TERM", "xterm-256color")
}

/// Does what a terminal does with a session until its program ends or this time goes by: reads it, keeps its screen and
/// answers. It gives how many bytes there were. It does not wait for the program.
pub(crate) fn be_its_terminal(session: &Session, size: Size, limit: Duration) -> io::Result<(u64, Screen)> {
    let mut screen = Screen::new(size);
    let end = Instant::now() + limit;
    let mut piece = vec![0; 1 << 16];
    let mut bytes = 0;
    while crate::signals::stopped().is_none() && Instant::now() < end {
        match session.read_within(&mut piece, Duration::from_millis(100).min(end - Instant::now()))? {
            Some(0) => break,
            Some(count) => {
                bytes += count as u64;
                screen.feed(&piece[..count]);
                let answers = screen.take_answers();
                if !answers.is_empty() {
                    // It may have ended, and nobody reads it any more.
                    let _ = session.write_all(&answers);
                }
            }
            None => {}
        }
    }
    Ok((bytes, screen))
}
