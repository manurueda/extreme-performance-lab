//! What the light renderer saves, and what it costs: the same recording given to a terminal as it is, and through
//! [`Renderer`].
//!
//! The terminal is ours: a pseudo-terminal, and at its other end [`Screen`], that reads everything and keeps the cells.
//! It draws nothing, so what a real terminal saves by drawing less is not in these numbers. The moments of drawing are
//! those of the clock of the recording, and nobody waits for them.

use crate::Size;
use crate::inside::millis;
use crate::pty::{self, wait_for};
use crate::recording::Recording;
use crate::render::{Options, Renderer, Start};
use crate::replay::Ready;
use crate::screen::{Role, Screen};
use lab_core::measure::{Measure, Unit};
use rustix::event::PollFlags;
use rustix::io::Errno;
use rustix::termios::{OptionalActions, tcgetattr, tcsetattr};
use std::io;
use std::os::fd::OwnedFd;
use std::time::{Duration, Instant};

/// How long a terminal can take without reading anything.
const PATIENCE: Duration = Duration::from_secs(30);

/// Compares both ways, so many times each, taking turns.
pub fn measure(name: &str, recording: &Recording, options: Options, times: u32) -> io::Result<Vec<Measure>> {
    let ready = Ready::new(recording);
    let size = recording.size;
    let mut pass = Measure::new("term.render").label("way", "pass").label("recording", name);
    let mut light = Measure::new("term.render")
        .label("way", "render")
        .label("recording", name)
        .label("frames_per_second", options.frames_per_second.to_string());
    let options = Options { role: Role::Between, ..options };
    let mut reference = Screen::new(size);
    reference.feed(ready.text());

    for time in 0..times {
        let mut one = || -> io::Result<()> {
            let (took, screen) = through_terminal(ready.text(), size)?;
            pass.sample("terminal_ms", Unit::Ms, millis(took));
            pass.sample("total_ms", Unit::Ms, millis(took));
            pass.sample("bytes_in", Unit::Bytes, ready.bytes() as f64);
            pass.sample("bytes_out", Unit::Bytes, ready.bytes() as f64);
            pass.sample("state_bytes", Unit::Bytes, 0.0);
            if !same(&reference, &screen) {
                return Err(io::Error::other("the terminal of the test does not keep what it is given"));
            }
            Ok(())
        };
        let mut other = || -> io::Result<()> {
            let start = Instant::now();
            let (bytes, renderer) = rendered(&ready, options);
            let render = start.elapsed();
            let (took, screen) = through_terminal(&bytes, size)?;
            light.sample("render_ms", Unit::Ms, millis(render));
            light.sample("terminal_ms", Unit::Ms, millis(took));
            light.sample("total_ms", Unit::Ms, millis(render + took));
            light.sample("bytes_in", Unit::Bytes, ready.bytes() as f64);
            light.sample("bytes_out", Unit::Bytes, bytes.len() as f64);
            light.sample("frames", Unit::Count, renderer.counts().frames as f64);
            light.sample("state_bytes", Unit::Bytes, renderer.memory_bytes() as f64);
            if !same(&reference, &screen) {
                light.failed(DIFFERENT);
            }
            Ok(())
        };
        if time % 2 == 0 {
            one()?;
            other()?;
        } else {
            other()?;
            one()?;
        }
    }
    light.notes.push(
        "The terminal reads and draws nothing. The state is an estimate: cells, without links or accents.".into(),
    );
    Ok(vec![pass, light])
}

/// What fails if the screens are not the same in the end. It is a mistake of the renderer.
pub const DIFFERENT: &str = "the last screen is not the same";

/// What the renderer sends, with the times of the recording.
fn rendered(ready: &Ready, options: Options) -> (Vec<u8>, Renderer) {
    let mut renderer = Renderer::new(ready.size, Start::Blank, options);
    let (start, mut out) = (Instant::now(), Vec::new());
    let mut last = start;
    for (when, piece) in ready.pieces() {
        let now = start + when;
        // What had to be drawn before this came.
        while let Some(due) = renderer.due().filter(|due| *due <= now) {
            renderer.draw(due, &mut out);
        }
        renderer.feed(piece, now, &mut out);
        last = now;
    }
    renderer.finish(last, &mut out);
    (out, renderer)
}

fn same(one: &Screen, other: &Screen) -> bool {
    let look = |screen: &Screen| (screen.cursor(), screen.is_alternate(), screen.text());
    look(one) == look(other)
}

/// Writes it into a terminal as a program does, and says how long it took to be read and kept at the other end.
fn through_terminal(bytes: &[u8], size: Size) -> io::Result<(Duration, Screen)> {
    let (ours, theirs) = pty::open(size)?;
    let mut raw = tcgetattr(&theirs)?;
    raw.make_raw();
    tcsetattr(&theirs, OptionalActions::Now, &raw)?;
    std::thread::scope(|scope| {
        let start = Instant::now();
        let reader = scope.spawn(|| read_all(&ours, size, bytes.len()));
        let mut left = bytes;
        let written = loop {
            if left.is_empty() {
                break Ok(());
            }
            match rustix::io::write(&theirs, left) {
                Ok(count) => left = &left[count..],
                Err(Errno::INTR) => {}
                Err(problem) => break Err(io::Error::from(problem)),
            }
        };
        let screen = reader.join().map_err(|_| io::Error::other("whoever reads the terminal has failed"))??;
        written?;
        Ok((start.elapsed(), screen))
    })
}

fn read_all(ours: &OwnedFd, size: Size, bytes: usize) -> io::Result<Screen> {
    let mut screen = Screen::new(size);
    let mut piece = vec![0; 1 << 16];
    let mut left = bytes;
    while left > 0 {
        match rustix::io::read(ours, &mut piece) {
            Ok(0) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the terminal has gone")),
            Ok(count) => {
                screen.feed(&piece[..count]);
                left = left.saturating_sub(count);
            }
            Err(Errno::AGAIN) => {
                if !wait_for(ours, PollFlags::IN, Instant::now() + PATIENCE)? {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "nothing comes out of the terminal"));
                }
            }
            Err(Errno::INTR) => {}
            Err(problem) => return Err(problem.into()),
        }
    }
    Ok(screen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{Kind, Length, recording};

    #[test]
    fn every_kind_ends_the_same_and_most_of_what_is_drawn_again_is_saved() {
        let mut parts = Vec::new();
        for kind in Kind::ALL {
            let one = recording(kind, 11, Size::USUAL, Length::bytes(300_000));
            let measures = measure(kind.name(), &one, Options::default(), 2).unwrap();
            let [pass, light] = &measures[..] else { panic!("two ways") };
            assert!(light.failures.is_empty(), "{light:?}");
            let bytes = |measure: &Measure| measure.metrics["bytes_out"].samples[0];
            assert_eq!(bytes(pass), light.metrics["bytes_in"].samples[0]);
            parts.push((kind, bytes(light) / bytes(pass)));
        }
        for (kind, part) in &parts {
            let most = match kind {
                Kind::Spinner | Kind::Redraw | Kind::Session => 0.5,
                // Everything that is written is new, so there is little to save.
                _ => 1.25,
            };
            assert!(*part < most, "{kind}: {parts:?}");
        }
    }
}
