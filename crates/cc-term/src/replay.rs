//! Writes a recording to the terminal where we run, and says how long the terminal took to have read all of it.
//!
//! What a program writes waits in the system and in the terminal, so to have written it says little. At the end we ask
//! the terminal something, and it answers when it has read everything that was before. That it has read it does not mean
//! that it has drawn it.

use crate::Size;
use crate::pieces::{is_question, pieces};
use crate::recording::Recording;
use crate::signals;
use crate::tty::{Outer, Question};
use std::io;
use std::time::{Duration, Instant};

/// How long we wait for a terminal that does not answer.
pub const PATIENCE: Duration = Duration::from_secs(60);

/// How fast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pace {
    /// As it was recorded, so many times faster.
    Own(f64),
    /// As fast as the terminal takes it.
    Fast,
}

/// A recording that is ready: without the questions that its program asked, because nobody waits for the answers now.
#[derive(Debug, Clone)]
pub struct Ready {
    text: String,
    /// Where each moment ends in the text, and when it is.
    moments: Vec<(Duration, usize)>,
    /// What is asked to know that the terminal has read everything.
    question: Question,
    /// How large the terminal was.
    pub size: Size,
}

/// How it went.
#[derive(Debug, Clone, Default)]
pub struct Played {
    /// How many bytes were written.
    pub bytes: usize,
    /// From the first byte until the terminal had read the last one.
    pub took: Duration,
    /// With its own pace: how late each moment was written.
    pub late: Vec<Duration>,
    /// With its own pace: how long the terminal took to answer now and then.
    pub round_trips: Vec<Duration>,
}

impl Ready {
    /// Takes the questions out.
    pub fn new(recording: &Recording) -> Self {
        let whole = recording.text();
        // A question can be cut between two moments, so they are looked for in the whole.
        let mut questions =
            pieces(&whole).filter(|piece| is_question(&whole, piece)).map(|piece| piece.range()).peekable();
        let (mut text, mut moments, mut at) = (String::with_capacity(whole.len()), Vec::new(), 0);
        for (when, piece) in recording.output() {
            let end = at + piece.len();
            while at < end {
                match questions.peek() {
                    Some(question) if question.start <= at => {
                        at = question.end.min(end).max(at);
                        if question.end <= at {
                            questions.next();
                        }
                    }
                    next => {
                        let until = next.map_or(end, |question| question.start.min(end));
                        text.push_str(&whole[at..until]);
                        at = until;
                    }
                }
            }
            moments.push((when, text.len()));
        }
        Self { text, moments, question: Question::Status, size: recording.size }
    }

    /// Asks this to know that everything was read. Our renderer answers some questions by itself, so to know it of the
    /// terminal behind it takes [`Question::Attributes`], that only the terminal answers.
    pub fn asking(self, question: Question) -> Self {
        Self { question, ..self }
    }

    /// How many bytes it has.
    pub fn bytes(&self) -> usize {
        self.text.len()
    }

    /// All of it.
    pub fn text(&self) -> &[u8] {
        self.text.as_bytes()
    }

    /// Each piece, and when it is.
    pub fn pieces(&self) -> impl Iterator<Item = (Duration, &[u8])> {
        let mut from = 0;
        self.moments
            .iter()
            .map(move |(when, to)| (*when, &self.text.as_bytes()[std::mem::replace(&mut from, *to)..*to]))
    }

    /// Writes it. The terminal has to be [raw](Outer::raw).
    pub fn play(&self, outer: &Outer, pace: Pace) -> io::Result<Played> {
        // Whatever is before us is not in our time.
        outer.write_all(b"\x1b[22;0t")?;
        self.ask(outer)?;
        let start = Instant::now();
        let mut played = Played { bytes: self.bytes(), ..Played::default() };
        match pace {
            Pace::Fast => outer.write_all(self.text.as_bytes())?,
            Pace::Own(speed) => self.play_slowly(outer, speed, start, &mut played)?,
        }
        self.ask(outer)?;
        played.took = start.elapsed();
        outer.write_all(CLEAN)?;
        Ok(played)
    }

    fn play_slowly(&self, outer: &Outer, speed: f64, start: Instant, played: &mut Played) -> io::Result<()> {
        let mut asked = start;
        for (when, piece) in self.pieces() {
            let due = start + when.div_f64(speed.clamp(0.001, 1e6));
            if !signals::pause(due.saturating_duration_since(Instant::now())) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "somebody asked us to end"));
            }
            played.late.push(due.elapsed());
            outer.write_all(piece)?;
            if asked.elapsed() > Duration::from_millis(500) {
                asked = Instant::now();
                self.ask(outer)?;
                played.round_trips.push(asked.elapsed());
            }
        }
        Ok(())
    }

    /// Waits until the terminal has read everything that was written before.
    pub(crate) fn ask(&self, outer: &Outer) -> io::Result<()> {
        match outer.ask(self.question, PATIENCE)? {
            Some(_) => Ok(()),
            None => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("the terminal did not answer in {} s", PATIENCE.as_secs()),
            )),
        }
    }

    /// Writes it again and again, as fast as the terminal takes it, until somebody says that it is enough. It is asked
    /// after each [`PIECE`], and what is left of the text then is not written.
    pub(crate) fn keep_writing(&self, outer: &Outer, is_enough: &mut dyn FnMut() -> bool) -> io::Result<()> {
        // Without anything to write it would only turn around.
        while !self.text.is_empty() {
            for piece in self.text.as_bytes().chunks(PIECE) {
                if is_enough() {
                    return Ok(());
                }
                outer.write_all(piece)?;
            }
        }
        Ok(())
    }
}

/// How much [`Ready::keep_writing`] writes at once.
pub(crate) const PIECE: usize = 32 * 1024;

/// Leaves a terminal as programs expect it, whatever the recording did with it: colours, screen, region, keys, mouse.
const CLEAN: &[u8] =
    b"\x1b[?2026l\x1b[m\x1b]8;;\x1b\\\x1b[?1049l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1004l\x1b[?1006l\
\x1b[?2004l\x1b[?1l\x1b>\x1b[=0u\x1b[4l\x1b[?6l\x1b[?7h\x1b(B\x0f\x1b[r\x1b[?25h\x1b[999;1H\x1b[23;0t\r\n";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording::{Moment, What};

    #[test]
    fn questions_are_taken_out_even_if_they_are_cut() {
        let output = |at: u64, text: &str| Moment { at: Duration::from_secs(at), what: What::Output(text.into()) };
        let recording = Recording {
            size: Size::USUAL,
            origin: None,
            moments: vec![
                output(1, "a\x1b[6"),
                output(2, "nb\x1b[c\x1b"),
                output(3, "]11;"),
                output(4, "?\x07"),
                output(5, "c"),
            ],
        };
        let ready = Ready::new(&recording);
        assert_eq!(ready.text, "abc");
        let ends: Vec<usize> = ready.moments.iter().map(|(_, end)| *end).collect();
        assert_eq!(ends, [1, 2, 2, 2, 3]);
    }
}
