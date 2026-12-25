//! More and more windows of a real terminal at once, all with the same work at the same moment.
//!
//! In each window there is our program, and all of them [begin together](crate::gate). First all write the same recording
//! as fast as their terminal takes it: that says how much each one and all of them read, and what it costs. Then one of
//! them asks the terminal questions while the others go on writing: that is what a person would feel in one window.
//!
//! It goes up until something says that it is too much: a window that does not work, an answer that takes too long, or a
//! machine that gets short of memory. **The processor is not such a sign**, because whoever writes as fast as possible
//! uses all that there is. **It opens windows**, that take the keyboard and lie on top of each other: a terminal can draw
//! less in one that nobody can see.

use crate::Size;
use crate::gate::Gate;
use crate::inside::{self, Job, Report, Together, millis, step};
use crate::probe::seen;
use crate::probe::terminals::{self, Ours, Way};
use crate::probe::watch::Watcher;
use crate::probe::{put, short_folder};
use crate::processes;
use crate::recording::Recording;
use crate::report::percentile;
use crate::rng::Rng;
use crate::signals;
use lab_core::event::Pressure;
use lab_core::measure::{Measure, Unit};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long the terminal is left alone when all of its windows are there.
const SETTLE: Duration = Duration::from_millis(1500);

/// How long from saying when to begin until that moment, so that all of them know it by then.
const SOON: Duration = Duration::from_millis(150);

/// More windows than this nobody asks for on purpose, and a Mac does not have so many terminals.
pub const MOST: usize = 1000;

/// What to do.
#[derive(Debug, Clone)]
pub struct Options {
    /// How many windows at once, one after another.
    pub levels: Vec<usize>,
    /// How many times each level is done.
    pub rounds: u32,
    /// How many times each window writes the recording.
    pub times: u32,
    /// How many questions one window asks while the others write.
    pub questions: u32,
    /// It is too much if one of 20 answers takes longer than this.
    pub late: Duration,
    /// Only the terminals with these names. None: all.
    pub only: Vec<String>,
    /// Each terminal in each of these ways, taking turns.
    pub ways: Vec<Way>,
    /// And each of those with all of its windows so, taking turns too. None: nobody looks at them.
    pub seen: Vec<seen::Seen>,
    /// For the order.
    pub seed: u64,
}

/// Goes up, and gives what came out of each terminal at each level to `show` when the level is over. What it gives in the
/// end is what was left out or not done, and why.
pub fn measure(
    recording: &Recording,
    options: &Options,
    show: &mut dyn FnMut(&Measure) -> io::Result<()>,
) -> io::Result<Vec<String>> {
    if !terminals::has_screen() {
        return Ok(vec![terminals::NO_SCREEN.into()]);
    }
    let folder = short_folder()?;
    let output = folder.path().join("output.cast");
    let mut bytes = Vec::new();
    recording.write(&mut bytes)?;
    put(&output, &bytes)?;
    let (terminals, mut cases, mut left_out) =
        terminals::prepare("term.windows", &options.only, &options.ways, &options.seen, folder.path());

    let mut rng = Rng::new(options.seed);
    for (at, count) in options.levels.iter().enumerate() {
        let mut level: Vec<(Measure, Option<String>)> =
            cases.iter().map(|case| (case.measure.clone().label("windows", count.to_string()), None)).collect();
        let mut order: Vec<usize> = (0..cases.len()).collect();
        for round in 0..options.rounds {
            rng.shuffle(&mut order);
            for one in &order {
                let ((measure, sign), case) = (&mut level[*one], &cases[*one]);
                if sign.is_some() || signals::stopped().is_some() {
                    continue;
                }
                let level = Level {
                    ours: &terminals[case.terminal],
                    way: case.way,
                    seen: case.seen,
                    count: *count,
                    place: folder.path().join(format!("{at}-{round}-{one}")),
                    output: &output,
                    size: recording.size,
                };
                std::fs::create_dir(&level.place)?;
                *sign = level.measure(options, measure);
            }
        }
        // What was cut in the middle says nothing.
        if signals::stopped().is_some() {
            return Ok(left_out);
        }
        let mut go_on = Vec::new();
        for ((mut measure, sign), case) in level.into_iter().zip(cases) {
            let kind = terminals[case.terminal].kind;
            measure.notes.extend(terminals::notes(kind, case.way, case.seen));
            measure.notes.push(if kind.shares() {
                "All its windows are of one process, that opens them.".into()
            } else {
                "Each window has a process of its own, although a person can open several in one.".into()
            });
            if *count > 1 && case.seen != Some(seen::Seen::Hidden) {
                measure
                    .notes
                    .push("The windows lie on top of each other, and what is covered may be drawn less.".into());
            }
            measure.notes.push(format!("Order drawn with the seed {}.", options.seed));
            match sign {
                Some(sign) => {
                    measure.notes.push(format!("Too much: {sign}."));
                    let (name, way) = (kind.name(), case.way);
                    let seen = case.seen.map(|seen| format!(", {seen}")).unwrap_or_default();
                    left_out.push(format!("{name} ({way}{seen}): no more than {count} windows, because {sign}"));
                }
                None => go_on.push(case),
            }
            show(&measure)?;
        }
        cases = go_on;
        if cases.is_empty() {
            break;
        }
    }
    Ok(left_out)
}

/// So many windows of one terminal, once.
struct Level<'a> {
    ours: &'a Ours,
    way: Way,
    seen: Option<seen::Seen>,
    count: usize,
    /// A folder of its own, where the windows meet.
    place: PathBuf,
    /// The recording.
    output: &'a Path,
    size: Size,
}

/// What was seen of one level from outside, and what came from inside.
#[derive(Default)]
struct Seen {
    /// How long each window took to be there, from the start of the first one.
    ready: Vec<Duration>,
    /// When all began to write.
    went_ns: u64,
    /// One for each window.
    reports: Vec<Report>,
    /// Time of the processor of all the processes of the terminal while they wrote, each counted once.
    cpu: Option<Duration>,
    /// How many processes the terminal had, and their memory before and after.
    processes: usize,
    memory: [Option<u64>; 2],
    watcher: Option<Watcher>,
    /// What there is to know about who saw the windows.
    note: Option<&'static str>,
}

impl Level<'_> {
    /// Adds what came out, and gives the sign that it is too much, if there is one.
    fn measure(&self, options: &Options, measure: &mut Measure) -> Option<String> {
        match self.run(options) {
            Ok(seen) => {
                let cores = std::thread::available_parallelism().map_or(1, usize::from);
                seen.write_down(measure, cores);
                seen.reports.iter().for_each(|report| terminals::check_size(measure, report, self.size));
                seen.too_much(options.late)
            }
            Err(problem) => {
                measure.failed(problem.to_string());
                Some(problem.to_string())
            }
        }
    }

    fn jobs(&self, options: &Options, patience: Duration) -> Vec<Job> {
        let job = |number| Job {
            rounds: options.times,
            far: true,
            renderer: self.way.frames_per_second(),
            together: Some(Together {
                gate: self.place.clone(),
                number,
                questions: options.questions,
                // Whoever is inside waits for all the others, so longer than we do.
                patience_ms: patience.as_millis() as u64 * 2,
            }),
            ..Job::new(self.output.to_owned(), self.size, self.place.join(format!("{number}.report")))
        };
        (0..self.count).map(job).collect()
    }

    fn run(&self, options: &Options) -> io::Result<Seen> {
        let count = self.count;
        // A minute, and more for each one: they share the machine.
        let patience = Duration::from_secs(60 + 4 * count as u64);
        let jobs = self.jobs(options, patience);
        let gate = Gate::new(&self.place);
        // Who has answered with a problem does not come any more.
        let mut is_lost = || {
            let reports = jobs.iter().filter(|job| job.report.exists());
            reports.filter_map(|job| inside::wait_report(&job.report, Duration::ZERO).ok()??.error).next()
        };

        let mut seen = Seen::default();
        let mut watcher = Watcher::start();
        let mut opened = self.ours.open(&self.place, &jobs, &mut || gate.arrivals(step::READY, count).len())?;
        let came = gate.everybody(step::READY, count, patience, &mut is_lost)?;
        seen.ready = came.iter().map(|came| Duration::from_nanos(came.saturating_sub(opened.launched_ns))).collect();
        let watched = self.seen.map(|seen| opened.watch(self.ours, seen, count)).transpose()?;
        if !signals::pause(SETTLE) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "somebody asked us to end"));
        }

        let before = self.ours.whose.each();
        seen.went_ns = gate.open(step::WRITE, SOON)?;
        gate.everybody(step::WRITE, count, patience, &mut is_lost)?;
        let after = self.ours.whose.each();
        seen.processes = after.len();
        seen.cpu = (!before.is_empty() && !after.is_empty()).then(|| processes::spent(&before, &after));
        seen.memory = [&before, &after].map(|each| processes::together(each).map(|usage| usage.memory_bytes));

        gate.open(step::ASK, SOON)?;
        gate.everybody(step::REST, 1, patience, &mut is_lost)?;
        // They go when they are told to rest.
        if let Some(watched) = watched {
            seen.note = watched.end()?;
        }
        gate.open(step::REST, Duration::ZERO)?;
        for job in &jobs {
            let report = inside::wait_report(&job.report, patience)?;
            let report = report.ok_or_else(|| io::Error::other("a window did not say how it went"))?;
            if let Some(problem) = report.error {
                return Err(io::Error::other(problem));
            }
            seen.reports.push(report);
        }
        watcher.stop();
        seen.watcher = Some(watcher);
        opened.end(Duration::from_secs(3));
        Ok(seen)
    }
}

impl Seen {
    fn write_down(&self, measure: &mut Measure, cores: usize) {
        let mut sample = |name: &str, unit, value| measure.sample(name, unit, value);
        self.ready.iter().for_each(|ready| sample("ready_ms", Unit::Ms, millis(*ready)));
        if let Some(last) = self.ready.iter().max() {
            sample("all_ready_ms", Unit::Ms, millis(*last));
        }
        for report in &self.reports {
            for time in &report.rounds_ms {
                sample("drain_ms", Unit::Ms, *time);
                sample("throughput_bytes_per_s", Unit::BytesPerSecond, report.bytes as f64 / (time / 1e3));
            }
            for time in &report.round_trips_ms {
                sample("round_trip_ms", Unit::Ms, *time);
            }
        }
        let bytes: u64 = self.reports.iter().map(|report| report.bytes * report.rounds_ms.len() as u64).sum();
        // All of them take until the last one has done, so their speeds are not added up.
        let ended = self.reports.iter().map(|report| report.ended_ns).max().unwrap_or(0);
        let took = Duration::from_nanos(ended.saturating_sub(self.went_ns)).as_secs_f64();
        if took > 0.0 && bytes > 0 {
            sample("all_throughput_bytes_per_s", Unit::BytesPerSecond, bytes as f64 / took);
        }
        if let Some(cpu) = self.cpu {
            sample("terminal_processes", Unit::Count, self.processes as f64);
            sample("cpu_ms", Unit::Ms, millis(cpu));
            if took > 0.0 {
                sample("cpu_ratio", Unit::Ratio, cpu.as_secs_f64() / (took * cores as f64));
            }
        }
        for (name, memory) in ["memory_before_bytes", "memory_after_bytes"].into_iter().zip(self.memory) {
            if let Some(memory) = memory {
                sample(name, Unit::Bytes, memory as f64);
            }
        }
        // One renderer for each window, so what they use together is a sum.
        let all = |of: fn(&Report) -> Option<f64>| self.reports.iter().map(of).sum::<Option<f64>>();
        if let Some(time) = all(|report| report.renderer_cpu_ms) {
            sample("renderer_cpu_ms", Unit::Ms, time);
        }
        if let Some(memory) = all(|report| report.renderer_memory.map(|memory| memory as f64)) {
            sample("renderer_memory_bytes", Unit::Bytes, memory);
        }
        (0..self.silent()).for_each(|_| measure.failed("no answer in 2 s"));
        if self.cpu.is_none() {
            let note =
                "What the terminal used is unknown: the system does not say which processes are its own.".to_owned();
            if !measure.notes.contains(&note) {
                measure.notes.push(note);
            }
        }
        if let Some(note) = self.note.filter(|note| !measure.notes.iter().any(|before| before == note)) {
            measure.notes.push(note.to_owned());
        }
        if let Some(watcher) = &self.watcher {
            watcher.write_down(measure, self.went_ns, ended);
        }
    }

    fn silent(&self) -> u64 {
        self.reports.iter().map(|report| report.silent).sum()
    }

    /// The sign that there is no room for more, of what went well.
    fn too_much(&self, late: Duration) -> Option<String> {
        let trips: Vec<f64> = self.reports.iter().flat_map(|report| report.round_trips_ms.iter().copied()).collect();
        let limit = millis(late);
        if self.silent() > 0 {
            return Some("the terminal left a question without an answer for 2 s".to_owned());
        }
        if let Some(slow) = percentile(&trips, 0.95).filter(|slow| *slow > limit) {
            return Some(format!("an answer took {slow:.0} ms, and the limit is {limit:.0} ms"));
        }
        // If it was so before, it is not because of the windows.
        match self.watcher.as_ref().and_then(Watcher::pressure) {
            Some((first, worst)) if worst > first && worst > Pressure::Normal => {
                Some("the machine got short of memory".to_owned())
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(bytes: u64, rounds_ms: &[f64], ended_ms: u64, round_trips_ms: &[f64]) -> Report {
        Report {
            bytes,
            rounds_ms: rounds_ms.to_vec(),
            ended_ns: ended_ms * 1_000_000,
            round_trips_ms: round_trips_ms.to_vec(),
            ..Report::default()
        }
    }

    #[test]
    fn all_together_are_as_fast_as_until_the_last_one_ends() {
        let seen = Seen {
            ready: vec![Duration::from_millis(300), Duration::from_millis(900)],
            went_ns: 1_000_000_000,
            reports: vec![
                report(1000, &[100.0, 100.0], 1200, &[4.0, 6.0]),
                // It is slower, and the first one waits for nobody.
                report(1000, &[250.0, 250.0], 1500, &[]),
            ],
            cpu: Some(Duration::from_millis(500)),
            processes: 3,
            memory: [Some(10), Some(20)],
            watcher: None,
            note: None,
        };
        let mut measure = Measure::new("x");
        seen.write_down(&mut measure, 4);
        let of = |name: &str| measure.metrics[name].samples.clone();
        assert_eq!(of("throughput_bytes_per_s"), [10_000.0, 10_000.0, 4000.0, 4000.0]);
        // 4000 bytes in half a second, and not the 14,000 for each second of both added up.
        assert_eq!(of("all_throughput_bytes_per_s"), [8000.0]);
        assert_eq!((of("all_ready_ms"), of("round_trip_ms")), (vec![900.0], vec![4.0, 6.0]));
        // One processor of four.
        assert_eq!((of("cpu_ratio"), of("terminal_processes")), (vec![0.25], vec![3.0]));
        assert!(measure.failures.is_empty() && !measure.metrics.contains_key("renderer_cpu_ms"), "{measure:?}");
        assert_eq!(seen.too_much(Duration::from_millis(100)), None);
    }

    #[test]
    fn what_nobody_says_is_not_a_zero() {
        let mut measure = Measure::new("x");
        Seen { reports: vec![report(1000, &[100.0], 100, &[])], ..Seen::default() }.write_down(&mut measure, 4);
        for name in ["cpu_ms", "cpu_ratio", "terminal_processes", "memory_after_bytes", "round_trip_ms"] {
            assert!(!measure.metrics.contains_key(name), "{name}: {measure:?}");
        }
        assert!(measure.notes.iter().any(|note| note.contains("unknown")), "{measure:?}");
    }

    #[test]
    fn it_is_too_much_when_somebody_would_notice() {
        let limit = Duration::from_millis(100);
        let seen = |trips: &[f64], silent| Seen {
            reports: vec![Report { silent, ..report(1, &[1.0], 1, trips) }],
            ..Seen::default()
        };
        // One of 40 is nothing. One of 10 is.
        let mut trips = vec![5.0; 39];
        trips.push(900.0);
        assert_eq!(seen(&trips, 0).too_much(limit), None);
        let sign = seen(&trips[30..], 0).too_much(limit).unwrap();
        assert!(sign.contains("the limit is 100 ms"), "{sign}");
        assert!(seen(&[5.0], 1).too_much(limit).unwrap().contains("without an answer"));
    }
}
