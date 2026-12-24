//! How long the terminal where we run takes to answer a question, when it has nothing to do and when it has.
//!
//! It is the way there and back: our bytes, the terminal that reads and answers, and its bytes. It is not the time from a
//! key to the screen, that nobody can see from here.

use crate::Size;
use crate::inside::millis;
use crate::recording::Recording;
use crate::replay::Ready;
use crate::rng::Rng;
use crate::signals;
use crate::synth::{self, Kind, Length};
use crate::tty::{Outer, Question};
use lab_core::measure::{Measure, Unit};
use std::io;
use std::time::{Duration, Instant};

/// How long an answer can take.
const LIMIT: Duration = Duration::from_secs(2);

/// After so many questions of a kind without an answer in a row, there will be none.
const ENOUGH: u64 = 3;

/// How much a terminal has in front of a question when it is busy.
const BUSY_BYTES: usize = 32 * 1024;

/// Asks so many times each question, with and without something to draw, in a drawn order. The terminal has to be
/// [raw](Outer::raw). It is done in the alternate screen, so nothing of it stays.
pub fn measure(outer: &Outer, times: u32, rng: &mut Rng) -> io::Result<Vec<Measure>> {
    let size = outer.size().unwrap_or(Size::USUAL);
    let output: Recording = synth::recording(Kind::Log, 1, size, Length::bytes(BUSY_BYTES));
    let busy = Ready::new(&output);
    let mut cases: Vec<(Question, bool, Measure, u64)> = Vec::new();
    for (question, name) in [(Question::Status, "dsr"), (Question::Cursor, "cursor"), (Question::Attributes, "da1")] {
        for is_busy in [false, true] {
            let measure = Measure::new("term.latency")
                .label("question", name)
                .label("load", if is_busy { "busy" } else { "idle" });
            cases.push((question, is_busy, measure, 0));
        }
    }
    outer.write_all(b"\x1b[?1049h\x1b[H")?;
    let done = ask_all(outer, times, rng, &busy, &mut cases);
    outer.write_all(b"\x1b[m\x1b[2J\x1b[?1049l")?;
    done?;

    let between = ["TMUX", "ZELLIJ", "STY"].into_iter().find(|name| std::env::var_os(name).is_some());
    let measures = cases.into_iter().map(|(_, is_busy, mut measure, _)| {
        if is_busy {
            measure.notes.push(format!("Each question is behind {} KiB of output.", BUSY_BYTES / 1024));
        }
        if let Some(between) = between {
            measure.notes.push(format!("{between} is set: who answers is the multiplexer, and not the terminal."));
        }
        measure
    });
    Ok(measures.collect())
}

fn ask_all(
    outer: &Outer,
    times: u32,
    rng: &mut Rng,
    busy: &Ready,
    cases: &mut [(Question, bool, Measure, u64)],
) -> io::Result<()> {
    let mut order: Vec<usize> = (0..cases.len()).collect();
    for _ in 0..times {
        rng.shuffle(&mut order);
        for at in &order {
            let (question, is_busy, measure, silent) = &mut cases[*at];
            if *silent >= ENOUGH {
                continue;
            }
            // Not always at the same distance from the moment in which it draws.
            if !signals::pause(Duration::from_micros(rng.between(500, 12_000) as u64)) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "somebody asked us to end"));
            }
            if *is_busy {
                outer.write_all(busy.text())?;
            }
            let start = Instant::now();
            match outer.ask(*question, LIMIT)? {
                Some(_) => {
                    measure.sample("round_trip_ms", Unit::Ms, millis(start.elapsed()));
                    *silent = 0;
                }
                None => {
                    measure.failed("no answer in 2 s");
                    *silent += 1;
                    // If it comes later, it is not the answer to the next one.
                    outer.forget_input();
                }
            }
        }
    }
    Ok(())
}
