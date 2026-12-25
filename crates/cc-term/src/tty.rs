//! The terminal where we run, the one of whoever looks at us.

use crate::Size;
use crate::pty::wait_for;
use rustix::event::PollFlags;
use rustix::fs::{Mode, OFlags};
use rustix::io::Errno;
use rustix::termios::{OptionalActions, Termios, isatty, tcgetattr, tcgetwinsize, tcsetattr, ttyname};
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::time::{Duration, Instant};

/// The terminal where we run. When it is let go, it is left as it was.
#[derive(Debug)]
pub struct Outer {
    device: OwnedFd,
    before: Option<Termios>,
}

/// A question that every terminal answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    /// Is it well? (DSR 5)
    Status,
    /// Where is the cursor? (DSR 6)
    Cursor,
    /// What kind is it? (DA1)
    Attributes,
}

impl Question {
    /// What is written to ask it.
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Self::Status => b"\x1b[5n",
            Self::Cursor => b"\x1b[6n",
            Self::Attributes => b"\x1b[c",
        }
    }

    /// The numbers of its answer, if it is in here. There can be other things before and behind, such as keys.
    pub fn answer(self, bytes: &[u8]) -> Option<Vec<u16>> {
        let starts = bytes.windows(2).enumerate().filter(|(_, two)| *two == b"\x1b[").map(|(at, _)| at + 2);
        starts.filter_map(|start| self.parse(&bytes[start..])).next()
    }

    fn parse(self, bytes: &[u8]) -> Option<Vec<u16>> {
        let length = bytes.iter().position(|byte| (0x40..=0x7e).contains(byte))?;
        let (inside, last) = (std::str::from_utf8(&bytes[..length]).ok()?, bytes[length]);
        let inside = match (self, last) {
            (Self::Status, b'n') | (Self::Cursor, b'R') => inside,
            (Self::Attributes, b'c') => inside.strip_prefix('?')?,
            _ => return None,
        };
        // A number that is not there is a zero: kitty and the Tern of Stencil end their attributes with one.
        let number = |part: &str| if part.is_empty() { Some(0) } else { part.parse().ok() };
        let numbers: Vec<u16> = inside.split(';').map(number).collect::<Option<_>>()?;
        // F3 with Shift looks like the place of the cursor in the first row, but nothing else does.
        (self != Self::Cursor || numbers.len() == 2).then_some(numbers)
    }
}

impl Outer {
    /// The terminal of standard output, or of input or error, or the one that we were started from. Nothing: there is
    /// none, as in a job of a server.
    pub fn open() -> Option<Self> {
        let how = OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC;
        let named = |fd: BorrowedFd<'_>| {
            let name = isatty(fd).then(|| ttyname(fd, Vec::new()).ok()).flatten()?;
            rustix::fs::open(name, how, Mode::empty()).ok()
        };
        // By its own name and not as /dev/tty, because on a Mac nobody can wait for that one.
        let device = named(rustix::stdio::stdout())
            .or_else(|| named(rustix::stdio::stdin()))
            .or_else(|| named(rustix::stdio::stderr()))
            .or_else(|| rustix::fs::open("/dev/tty", how, Mode::empty()).ok())?;
        Some(Self { device, before: None })
    }

    /// How large it is, if it knows.
    pub fn size(&self) -> Option<Size> {
        Size::from_winsize(tcgetwinsize(&self.device).ok()?)
    }

    /// From here on every key arrives at once and as it is, and nothing is written by itself.
    pub fn raw(&mut self) -> io::Result<()> {
        let now = tcgetattr(&self.device)?;
        let mut raw = now.clone();
        raw.make_raw();
        self.before.get_or_insert(now);
        Ok(tcsetattr(&self.device, OptionalActions::Now, &raw)?)
    }

    /// Leaves it as it was before [`Self::raw`].
    pub fn restore(&mut self) {
        if let Some(before) = self.before.take() {
            let _ = tcsetattr(&self.device, OptionalActions::Now, &before);
        }
    }

    /// Writes all of this. It waits as long as the terminal does.
    pub fn write_all(&self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            match rustix::io::write(&self.device, bytes) {
                Ok(count) => bytes = &bytes[count..],
                // Somebody wants us to end, and a terminal that has stopped would not let us.
                Err(Errno::INTR) if crate::signals::stopped().is_some() => {
                    return Err(io::Error::other("somebody asked us to end"));
                }
                Err(Errno::INTR) => {}
                Err(problem) => return Err(problem.into()),
            }
        }
        Ok(())
    }

    /// Reads what somebody types or the terminal answers, and waits for it until this moment at most. Zero: there is no
    /// terminal any more.
    pub fn read_until(&self, buffer: &mut [u8], end: Instant) -> io::Result<Option<usize>> {
        while wait_for(&self.device, PollFlags::IN, end)? {
            match rustix::io::read(&self.device, &mut *buffer) {
                Ok(count) => return Ok(Some(count)),
                Err(Errno::INTR | Errno::AGAIN) => {}
                Err(Errno::IO) => return Ok(Some(0)),
                Err(problem) => return Err(problem.into()),
            }
        }
        Ok(None)
    }

    /// Waits for the answer to a question that somebody has already asked. Nothing: it did not come in this time. It has
    /// to be [raw](Self::raw), or the answer waits for somebody to press Enter.
    pub fn wait_answer(&self, question: Question, limit: Duration) -> io::Result<Option<Vec<u16>>> {
        let end = Instant::now() + limit;
        let (mut all, mut piece) = (Vec::new(), [0; 1024]);
        loop {
            match self.read_until(&mut piece, end)? {
                None => return Ok(None),
                Some(0) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the terminal has gone")),
                Some(count) => all.extend_from_slice(&piece[..count]),
            }
            if let Some(numbers) = question.answer(&all) {
                return Ok(Some(numbers));
            }
            if all.len() > 1 << 16 {
                // An answer has a few bytes, so it can only be in the end.
                all.drain(..all.len() - 64);
            }
        }
    }

    /// Asks and waits for the answer.
    pub fn ask(&self, question: Question, limit: Duration) -> io::Result<Option<Vec<u16>>> {
        self.write_all(question.bytes())?;
        self.wait_answer(question, limit)
    }

    /// Throws away what is waiting to be read.
    pub fn forget_input(&self) {
        let _ = rustix::termios::tcflush(&self.device, rustix::termios::QueueSelector::IFlush);
    }
}

impl AsFd for Outer {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.device.as_fd()
    }
}

impl Drop for Outer {
    fn drop(&mut self) {
        self.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_found_among_other_things() {
        assert_eq!(Question::Status.answer(b"q\x1b[A\x1b[0n"), Some(vec![0]));
        assert_eq!(Question::Cursor.answer(b"\x1b[0n\x1b[12;40R"), Some(vec![12, 40]));
        assert_eq!(Question::Attributes.answer(b"\x1b[>1;2c\x1b[?62;22cx"), Some(vec![62, 22]));
        assert_eq!(Question::Attributes.answer(b"\x1b[?62;52;c"), Some(vec![62, 52, 0]));
        for half in ["", "\x1b", "\x1b[", "\x1b[12;4", "\x1b[12R", "\x1b[R", "\x1b[>0;1c", "\x1b[x;yR"] {
            assert_eq!(Question::Cursor.answer(half.as_bytes()), None, "{half:?}");
            assert_eq!(Question::Attributes.answer(half.as_bytes()), None, "{half:?}");
        }
    }
}
