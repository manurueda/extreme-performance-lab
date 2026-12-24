//! How many terminals with something in them this computer can take at once.
//!
//! In each one there is a program that writes a [synthetic session](crate::synth) at its own pace, and we are the
//! terminal of all of them: we read, keep the screens and answer. When a program is late, or the terminal takes long to
//! answer, the computer has no more to give. **They are not agents**: an agent thinks, builds and searches, and all of
//! that costs more than its text. And who draws is not here, because these terminals are hidden.

use crate::Size;
use crate::inside::{self, Job, millis};
use crate::probe::{as_if_alone, ourselves, put, short_folder};
use crate::processes;
use crate::pty::{Session, timespec};
use crate::report::{median, percentile};
use crate::screen::Screen;
use crate::signals;
use crate::synth::{self, Kind, Length};
use lab_core::measure::{Measure, Unit};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::process::{Resource, getrlimit, setrlimit};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How many different sessions there are. With more terminals than this, some have the same.
const DIFFERENT: usize = 8;

/// What to do.
#[derive(Debug, Clone)]
pub struct Options {
    /// How many at once, one after another.
    pub levels: Vec<usize>,
    /// How long each level lasts.
    pub time: Duration,
    /// How large each terminal is.
    pub size: Size,
    /// It is saturated if one of 20 moments is later than this.
    pub late: Duration,
    /// For the sessions.
    pub seed: u64,
}

impl Options {
    /// 1, 2, 5, 10, 25, 50, 100 and on, until this many.
    pub fn levels_until(most: usize) -> Vec<usize> {
        let first = [1, 2, 5, 10, 25, 50];
        let rest = (0..)
            .flat_map(|power: u32| [100, 250, 500].map(|n: usize| n.saturating_mul(10usize.saturating_pow(power))));
        let mut levels: Vec<usize> = first.into_iter().chain(rest).take_while(|level| *level < most).collect();
        levels.push(most.max(1));
        levels
    }
}

/// Goes up until something says that there is no more, and gives each level to `show` when it is over. What it gives in
/// the end is the sign, or nothing if it was not reached.
pub fn measure(options: &Options, show: &mut dyn FnMut(&Measure) -> io::Result<()>) -> io::Result<Option<String>> {
    allow_many_files();
    let folder = short_folder()?;
    let recordings: Vec<PathBuf> = (0..DIFFERENT)
        .map(|at| {
            let length = Length::time(options.time);
            let recording = synth::recording(Kind::Session, options.seed + at as u64, options.size, length);
            let path = folder.path().join(format!("{at}.cast"));
            let mut bytes = Vec::new();
            recording.write(&mut bytes)?;
            put(&path, &bytes).map(|()| path)
        })
        .collect::<io::Result<_>>()?;
    for (at, count) in options.levels.iter().enumerate() {
        if signals::stopped().is_some() {
            return Ok(None);
        }
        let level = folder.path().join(format!("level{at}"));
        std::fs::create_dir(&level)?;
        let (mut measure, sign) = one_level(*count, &level, &recordings, options)?;
        if signals::stopped().is_some() {
            return Ok(None);
        }
        if let Some(sign) = &sign {
            measure.notes.push(format!("Saturated: {sign}."));
        }
        measure.notes.push("Synthetic sessions in hidden terminals. They are not agents.".into());
        show(&measure)?;
        if sign.is_some() {
            return Ok(sign);
        }
    }
    Ok(None)
}

/// A terminal needs one, and many systems give 256 to each program if it does not ask for more.
fn allow_many_files() {
    let mut limit = getrlimit(Resource::Nofile);
    // On a Mac it says that there is no limit, and does not take more than this.
    let most = limit.maximum.unwrap_or(u64::MAX).min(10_240);
    if limit.current.is_some_and(|now| now < most) {
        limit.current = Some(most);
        let _ = setrlimit(Resource::Nofile, limit);
    }
}

struct Terminal {
    session: Session,
    screen: Screen,
    report: PathBuf,
    ready: Option<Duration>,
    over: bool,
}

fn one_level(
    count: usize,
    folder: &Path,
    recordings: &[PathBuf],
    options: &Options,
) -> io::Result<(Measure, Option<String>)> {
    let mut measure = Measure::new("term.scale").label("terminals", count.to_string());
    let us = ourselves()?;
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let mut sessions = Vec::new();
    let begin = Instant::now();
    for at in 0..count {
        if signals::stopped().is_some() {
            return Ok((measure, None));
        }
        let job = Job {
            recording: recordings[at % recordings.len()].clone(),
            rounds: 0,
            own_pace: true,
            round_trips: 0,
            size: options.size,
            settle_ms: 0,
            wait_for_go: true,
            whose: None,
            report: folder.join(format!("{at}.report")),
        };
        let path = folder.join(format!("{at}.job"));
        let started = put(&path, &serde_json::to_vec(&job)?)
            .and_then(|()| Session::start(as_if_alone(Command::new(&us).arg("inside").arg(&path)), options.size));
        match started {
            Ok(session) => sessions.push((session, job.report)),
            Err(problem) => {
                measure.failed(format!("the system did not start another one: {problem}"));
                let had = sessions.len();
                return Ok((measure, Some(format!("the system gave {had} terminals and not one more ({problem})"))));
            }
        }
    }
    measure.sample("start_ms", Unit::Ms, millis(begin.elapsed()));
    // Not before: to start a program, the system copies the tables of the memory that we have. With a screen for each
    // terminal that is there already, each one would take longer to start than the one before, and that would be us.
    let mut terminals: Vec<Terminal> = sessions
        .into_iter()
        .map(|(session, report)| Terminal {
            session,
            screen: Screen::new(options.size),
            report,
            ready: None,
            over: false,
        })
        .collect();

    // Each thread is the terminal of some of them. All wait until everybody is ready, and then all begin.
    let threads = cores.min(count).max(1);
    let share = count.div_ceil(threads);
    let (ready, over, give_up) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicBool::new(false));
    let pids: Vec<_> = terminals.iter().map(|terminal| terminal.session.pid()).collect();
    let patience = Duration::from_secs(30) + Duration::from_millis(20) * count as u32;
    // What we and all of them had used when they began, and in the middle, with everybody at work.
    let used = || Some((Instant::now(), used_by_us()?, processes::total(pids.iter().copied())?));
    let (mut went, mut first, mut middle) = (None, None, None);
    let failed = std::thread::scope(|scope| {
        let workers: Vec<_> = terminals
            .chunks_mut(share)
            .map(|mine| {
                let work = || {
                    let end = be_their_terminal(mine, count, &ready, &over, &give_up, begin);
                    if end.is_err() {
                        give_up.store(true, Ordering::SeqCst);
                    }
                    end
                };
                scope.spawn(work)
            })
            .collect();
        let start = Instant::now();
        while over.load(Ordering::SeqCst) < count && !workers.iter().all(|worker| worker.is_finished()) {
            if went.is_none() && ready.load(Ordering::SeqCst) == count {
                went = Some(Instant::now());
                first = used();
            }
            if middle.is_none() && went.is_some_and(|went| went.elapsed() > options.time / 2) {
                middle = used();
            }
            let limit = went.map_or(start + patience, |went| went + options.time * 3 + patience);
            if Instant::now() > limit || signals::stopped().is_some() {
                give_up.store(true, Ordering::SeqCst);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let ends: Vec<_> = workers.into_iter().map(|worker| worker.join()).collect();
        ends.into_iter().find_map(|end| match end {
            Ok(end) => end.err().map(|problem| problem.to_string()),
            Err(_) => Some("whoever reads the terminals has failed".into()),
        })
    });
    if let Some(problem) = failed {
        measure.failed(problem);
    }

    let (mut late, mut answers) = (Vec::new(), Vec::new());
    for mut terminal in terminals {
        match terminal.ready {
            Some(ready) => measure.sample("ready_ms", Unit::Ms, millis(ready)),
            None => measure.failed("it did not begin"),
        }
        let report = inside::wait_report(&terminal.report, Duration::ZERO)?;
        terminal.session.kill()?;
        match report {
            Some(report) if report.error.is_none() => {
                late.extend(percentile(&report.late_ms, 0.95));
                answers.extend(median(&report.round_trips_ms));
            }
            Some(report) => measure.failed(report.error.unwrap_or_default()),
            None if terminal.ready.is_some() => measure.failed("it did not end in time"),
            None => {}
        }
    }
    late.iter().for_each(|value| measure.sample("late_ms_p95", Unit::Ms, *value));
    answers.iter().for_each(|value| measure.sample("round_trip_ms_p50", Unit::Ms, *value));
    let mut busy = None;
    if let Some((then, ours, theirs)) = middle {
        measure.sample("programs_memory_bytes", Unit::Bytes, theirs.memory_bytes as f64);
        if let Some((start, ours_before, theirs_before)) = first {
            let used = (ours + theirs.cpu).saturating_sub(ours_before + theirs_before.cpu);
            let ratio = used.as_secs_f64() / ((then - start).as_secs_f64() * cores as f64);
            measure.sample("cpu_ratio", Unit::Ratio, ratio);
            measure.notes.push("The processor is what these programs and we used of all its cores.".into());
            busy = Some(ratio).filter(|ratio| *ratio > 0.9);
        }
    }

    let limit = millis(options.late);
    let slow = percentile(&late, 0.95).filter(|late| *late > limit);
    let sign = if let Some(ratio) = busy {
        Some(format!("they and we used {:.0} % of the processor", ratio * 100.0))
    } else if let Some(slow) = slow {
        Some(format!("what they wrote was {slow:.0} ms late, and the limit is {limit:.0} ms"))
    } else if !measure.failures.is_empty() {
        Some("some of them did not work".to_owned())
    } else {
        None
    };
    Ok((measure, sign))
}

/// Time of the processor of this program.
fn used_by_us() -> Option<Duration> {
    processes::usage(rustix::process::getpid()).map(|usage| usage.cpu)
}

fn be_their_terminal(
    mine: &mut [Terminal],
    count: usize,
    ready: &AtomicUsize,
    over: &AtomicUsize,
    give_up: &AtomicBool,
    begin: Instant,
) -> io::Result<()> {
    let mut piece = vec![0; 1 << 16];
    let mut went = false;
    loop {
        if give_up.load(Ordering::SeqCst) || mine.iter().all(|terminal| terminal.over) {
            return Ok(());
        }
        if !went && ready.load(Ordering::SeqCst) == count {
            went = true;
            for terminal in mine.iter().filter(|terminal| !terminal.over) {
                terminal.session.write_all(b"g")?;
            }
        }
        let open: Vec<usize> = (0..mine.len()).filter(|at| !mine[*at].over).collect();
        let can_read: Vec<usize> = {
            let mut all: Vec<_> = open.iter().map(|at| PollFd::new(&mine[*at].session, PollFlags::IN)).collect();
            match poll(&mut all, Some(&timespec(Duration::from_millis(if went { 50 } else { 5 })))) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(problem) => return Err(problem.into()),
            }
            let has_something = |one: &PollFd<'_>| !one.revents().is_empty();
            open.iter().zip(&all).filter(|(_, one)| has_something(one)).map(|(at, _)| *at).collect()
        };
        for at in can_read {
            let terminal = &mut mine[at];
            match terminal.session.read_within(&mut piece, Duration::ZERO)? {
                Some(0) => {
                    terminal.over = true;
                    over.fetch_add(1, Ordering::SeqCst);
                    // The others do not wait for one that ended before it began.
                    if terminal.ready.is_none() {
                        ready.fetch_add(1, Ordering::SeqCst);
                    }
                }
                Some(length) => {
                    if terminal.ready.is_none() {
                        terminal.ready = Some(begin.elapsed());
                        ready.fetch_add(1, Ordering::SeqCst);
                    }
                    terminal.screen.feed(&piece[..length]);
                    let answers = terminal.screen.take_answers();
                    if !answers.is_empty() {
                        // If it has ended, nobody waits for the answer.
                        let _ = terminal.session.write_all(&answers);
                    }
                }
                None => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_go_up_and_end_where_somebody_says() {
        assert_eq!(Options::levels_until(1), [1]);
        assert_eq!(Options::levels_until(100), [1, 2, 5, 10, 25, 50, 100]);
        assert_eq!(Options::levels_until(1200), [1, 2, 5, 10, 25, 50, 100, 250, 500, 1000, 1200]);
    }
}
