//! Between a program in a terminal of ours and the terminal where we run: what somebody types goes in, and what the
//! program writes comes out through whoever wants to do something with it.

use crate::pty::{Session, timespec};
use crate::render::{Renderer, Start};
use crate::signals;
use crate::size::Size;
use crate::tty::{Outer, Question};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use std::io;
use std::process::ExitStatus;
use std::time::{Duration, Instant};

/// After the program ends, how long we wait for the last thing that it wrote.
const LAST_WORDS: Duration = Duration::from_millis(500);

/// We do not read more keys while the program has so many to read.
const MOST_WAITING: usize = 1 << 20;

/// Whoever does something with what a program writes.
pub trait Through {
    /// The program wrote this. What has to go to the terminal is added to `out`.
    fn output(&mut self, bytes: &[u8], now: Instant, out: &mut Vec<u8>) -> io::Result<()>;

    /// When [`Self::tick`] has to be called, if it has to.
    fn due(&self) -> Option<Instant> {
        None
    }

    /// The moment has come.
    fn tick(&mut self, _now: Instant, _out: &mut Vec<u8>) {}

    /// The terminal has another size now. The program knows already.
    fn resized(&mut self, _size: Size, _now: Instant) -> io::Result<()> {
        Ok(())
    }

    /// What it says to the program by itself.
    fn answers(&mut self) -> Vec<u8> {
        Vec::new()
    }

    /// The program has ended.
    fn finish(&mut self, _now: Instant, _out: &mut Vec<u8>) {}
}

impl Through for Renderer {
    fn output(&mut self, bytes: &[u8], now: Instant, out: &mut Vec<u8>) -> io::Result<()> {
        self.feed(bytes, now, out);
        Ok(())
    }

    fn due(&self) -> Option<Instant> {
        Self::due(self)
    }

    fn tick(&mut self, now: Instant, out: &mut Vec<u8>) {
        self.draw(now, out);
    }

    fn resized(&mut self, size: Size, now: Instant) -> io::Result<()> {
        self.resize(size, now);
        Ok(())
    }

    fn answers(&mut self) -> Vec<u8> {
        self.take_answers()
    }

    fn finish(&mut self, now: Instant, out: &mut Vec<u8>) {
        Self::finish(self, now, out);
    }
}

/// Where the cursor of this terminal is, to draw below what is there. It has to be [raw](Outer::raw).
pub fn where_to_start(outer: &Outer) -> Start {
    match outer.ask(Question::Cursor, Duration::from_millis(500)) {
        Ok(Some(place)) if place[0] > 0 => {
            // If it is not at the beginning of a line, it goes to the next one, as a shell does.
            let row = usize::from(place[0]) - 1;
            let last = outer.size().map_or(row, |size| usize::from(size.rows) - 1);
            match place[1] {
                0 | 1 => Start::Below(row),
                _ if outer.write_all(b"\r\n").is_ok() => Start::Below((row + 1).min(last)),
                _ => Start::Clean,
            }
        }
        _ => Start::Clean,
    }
}

/// Goes on until the program ends, and says how it did. If somebody asks us to end, the program is killed.
///
/// `outer` has to be [raw](Outer::raw). Without it nobody types, and `show` gets what would be drawn.
pub fn run(
    session: &mut Session,
    outer: Option<&Outer>,
    through: &mut dyn Through,
    show: &mut dyn FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<ExitStatus> {
    let mut piece = vec![0; 1 << 16];
    let (mut out, mut typed): (Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new());
    let mut listening = outer;
    let mut ended_at = None;
    loop {
        if signals::stopped().is_some() {
            session.kill()?;
            break;
        }
        if signals::take_resized()
            && let Some(size) = outer.and_then(Outer::size).filter(|size| *size != session.size())
        {
            session.resize(size)?;
            through.resized(size, Instant::now())?;
        }
        // Whoever is in the background can hold the terminal open for ever after the program has ended.
        if ended_at.is_none() && session.try_wait()?.is_some() {
            ended_at = Some(Instant::now());
        }
        if ended_at.is_some_and(|ended| ended.elapsed() > LAST_WORDS) {
            break;
        }

        let now = Instant::now();
        // Short enough to see soon that the program has ended when somebody else has the terminal.
        let mut wait = Duration::from_millis(if ended_at.is_some() { 20 } else { 200 });
        if let Some(due) = through.due() {
            wait = wait.min(due.saturating_duration_since(now));
        }
        let (mut can_read, mut has_keys) = (false, false);
        {
            let how = if typed.is_empty() { PollFlags::IN } else { PollFlags::IN | PollFlags::OUT };
            let waker = signals::waker();
            let mut all = vec![PollFd::new(&*session, how)];
            all.extend(waker.as_ref().map(|waker| PollFd::new(waker, PollFlags::IN)));
            let listens = listening.filter(|_| typed.len() < MOST_WAITING);
            all.extend(listens.map(|outer| PollFd::new(outer, PollFlags::IN)));
            match poll(&mut all, Some(&timespec(wait))) {
                Ok(_) | Err(Errno::INTR) => {}
                Err(problem) => return Err(problem.into()),
            }
            can_read |= all[0].revents().intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR);
            has_keys |= listens.is_some() && all.last().is_some_and(|keys| !keys.revents().is_empty());
        }
        signals::forget();

        if can_read {
            match session.read_within(&mut piece, Duration::ZERO)? {
                Some(0) => break,
                Some(count) => through.output(&piece[..count], Instant::now(), &mut out)?,
                None => {}
            }
        }
        if let (true, Some(outer)) = (has_keys, listening) {
            match outer.read_until(&mut piece, now)? {
                // The window has gone. The program finds out from its own terminal when we let go of it.
                Some(0) => listening = None,
                Some(count) => typed.extend_from_slice(&piece[..count]),
                None => {}
            }
        }
        typed.extend(through.answers());
        if !typed.is_empty() {
            match session.write_some(&typed) {
                Ok(count) => drop(typed.drain(..count)),
                // It has ended, and nobody will read this.
                Err(_) => typed.clear(),
            }
        }
        let now = Instant::now();
        if through.due().is_some_and(|due| due <= now) {
            through.tick(now, &mut out);
        }
        if !out.is_empty() {
            show(&out)?;
            out.clear();
        }
    }
    let status = session.wait()?;
    through.finish(Instant::now(), &mut out);
    if !out.is_empty() {
        show(&out)?;
    }
    Ok(status)
}
