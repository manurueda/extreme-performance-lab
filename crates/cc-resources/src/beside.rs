//! What builds and agents take from each other: builds alone, agents alone, and both at once, each build on its own or with
//! turns. Inside of the builds, how long the compilers worked and how long the linkers ([`crate::stopwatch`]).
//!
//! An agent here is a command that somebody gives. It can be the real Claude Code with a provider that is not the real one,
//! or a script that reads and looks for things as an agent does.

use crate::contention::{Private, Turn, numbered, one, prepare, pressure, watch, with_turns};
use crate::stopwatch::{Note, Stopwatch, Who};
use anyhow::{Context, Result};
use cc_host::Finished;
use clap::{Args, ValueEnum};
use lab_core::clock::{Clock, SystemClock};
use lab_core::event::Pressure;
use lab_core::lab::Lab;
use lab_core::measure::{Measure, Unit};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::ScopedJoinHandle;
use std::time::{Duration, Instant};

/// How to ask it.
#[derive(Debug, Args)]
pub struct Options {
    /// How many builds at once.
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u32).range(1..=128))]
    builds: u32,
    /// How many agents at once.
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u32).range(1..=128))]
    agents: u32,
    /// How many sessions each agent has, one after another.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=1000))]
    sessions: u32,
    /// What a shell does for one session of an agent. `{copy}` is the number of the agent.
    #[arg(long, value_name = "SCRIPT")]
    agent: String,
    /// How many times. In each one there are builds alone, agents alone and both, and each time another one is first.
    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u32).range(1..=1000))]
    repeat: u32,
    /// Only this way for the builds. If not, both, taking turns.
    #[arg(long)]
    queue: Option<Queue>,
    /// How many processors each build keeps busy for sure.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=4096))]
    cpus: u32,
    /// How much memory each build may need.
    #[arg(long, default_value = "2G", value_parser = crate::cli::bytes)]
    memory: u64,
    /// What a shell does before each build, outside of the time, such as `rm -rf target-{copy}`.
    #[arg(long, value_name = "SCRIPT")]
    prepare: Option<String>,
    /// How long one build or one session may take, in seconds.
    #[arg(long, default_value_t = 3600, value_parser = clap::value_parser!(u64).range(1..=86_400))]
    seconds: u64,
    /// The build, after `--`. `{copy}` is its number, so that each one can have a folder of its own.
    #[arg(last = true, required = true)]
    build: Vec<String>,
}

/// How the builds go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Queue {
    /// Each one on its own.
    Without,
    /// With turns and one jobserver. Agents never wait for a turn.
    With,
}

/// Who is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    Builds,
    Agents,
    Both,
}

const EACH: [What; 3] = [What::Builds, What::Agents, What::Both];

/// From when to when, on the clock of [`Note`].
type Span = (u64, u64);

/// Something that ran.
struct Ran {
    finished: Finished,
    waited: Duration,
    span: Span,
}

/// How one way went.
struct Round {
    wall: Duration,
    builds: Vec<Ran>,
    agents: Vec<Ran>,
    notes: Vec<Note>,
    worst: Option<Pressure>,
    swap: Option<u64>,
}

/// Measures everything, and prints a measure for each way. Whether everybody ended well.
pub fn run(options: &Options, lab: &Lab) -> Result<bool> {
    let folder = Private::new()?;
    let stopwatch = Stopwatch::new(&folder.0.join("stopwatch"), &std::env::current_exe()?)?;
    let queues = match options.queue {
        Some(one) => vec![one],
        None => vec![Queue::Without, Queue::With],
    };
    let mut all: Vec<[Measure; 3]> = queues.iter().map(|queue| EACH.map(|what| new(options, *queue, what))).collect();
    for round in 0..options.repeat as usize {
        for turn in 0..queues.len() {
            let which = (round + turn) % queues.len();
            let mut rounds = [None, None, None];
            for step in 0..EACH.len() {
                let what = (round + step) % EACH.len();
                let go = |lab: Option<&Lab>| once(options, EACH[what], lab, &stopwatch);
                let done = match queues[which] {
                    Queue::With if EACH[what] != What::Agents => with_turns(lab, |own| go(Some(own)))?,
                    _ => go(None)?,
                };
                if record(&done, &mut all[which][what]) {
                    rounds[what] = Some(done);
                }
            }
            if let [Some(builds), Some(agents), Some(both)] = &rounds {
                lost(&builds.builds, &both.builds, "build", &mut all[which][2]);
                lost(&agents.agents, &both.agents, "agent", &mut all[which][2]);
            }
        }
    }
    let all: Vec<_> = all.iter().flatten().collect();
    for measure in &all {
        measure.print()?;
    }
    Ok(all.iter().all(|measure| measure.failures.is_empty()))
}

fn new(options: &Options, queue: Queue, what: What) -> Measure {
    let queue = if queue == Queue::With { "with" } else { "without" };
    let word = match what {
        What::Builds => "builds",
        What::Agents => "agents",
        What::Both => "both",
    };
    let mut measure = Measure::new("resources.beside").label("queue", queue).label("what", word);
    if what != What::Agents {
        measure = measure.label("builds", options.builds.to_string());
    }
    if what != What::Builds {
        measure = measure.label("agents", options.agents.to_string());
    }
    measure
}

/// All of them at once. With a lab, each build waits for its turn there.
fn once(options: &Options, what: What, lab: Option<&Lab>, stopwatch: &Stopwatch) -> Result<Round> {
    let limit = Duration::from_secs(options.seconds);
    let builds = if what == What::Agents { 0 } else { options.builds };
    let agents = if what == What::Builds { 0 } else { options.agents };
    if let Some(script) = &options.prepare {
        prepare(script, builds, limit)?;
    }
    // Whatever a build of before that did not end well left.
    stopwatch.take()?;
    let over = AtomicBool::new(false);
    let build = |copy: u32| {
        let words: Vec<_> = options.build.iter().map(|word| numbered(word, copy)).collect();
        let turn = lab.map(|lab| Turn { lab, cpus: options.cpus, memory: options.memory, label: format!("copy {copy}") });
        timed(|| one(&words, turn, limit, |command| stopwatch.prepare(command)))
    };
    let agent = |copy: u32| {
        let words = ["sh".to_owned(), "-c".to_owned(), numbered(&options.agent, copy)];
        (0..options.sessions).map(|_| timed(|| one(&words, None, limit, |_| ()))).collect::<Result<Vec<_>>>()
    };
    let (build, agent) = (&build, &agent);
    let mut round = std::thread::scope(|scope| {
        let watcher = scope.spawn(|| watch(&over));
        let began = Instant::now();
        let builds: Vec<_> = (0..builds).map(|copy| scope.spawn(move || build(copy))).collect();
        let agents: Vec<_> = (0..agents).map(|copy| scope.spawn(move || agent(copy))).collect();
        let builds: Vec<_> = builds.into_iter().map(joined).collect();
        let agents: Vec<_> = agents.into_iter().map(joined).collect();
        let wall = began.elapsed();
        over.store(true, Ordering::Relaxed);
        let (worst, swap) = watcher.join().unwrap_or_default();
        let agents = agents.into_iter().collect::<Result<Vec<_>>>()?.into_iter().flatten().collect();
        let builds = builds.into_iter().collect::<Result<_>>()?;
        anyhow::Ok(Round { wall, builds, agents, notes: Vec::new(), worst, swap })
    })?;
    round.notes = stopwatch.take().context("the notes of the compilers")?;
    Ok(round)
}

fn joined<T>(thread: ScopedJoinHandle<'_, Result<T>>) -> Result<T> {
    thread.join().unwrap_or_else(|_| Err(anyhow::anyhow!("a thread of ours panicked")))
}

fn timed(run: impl FnOnce() -> Result<(Finished, Duration)>) -> Result<Ran> {
    let begin = SystemClock.now().mono_ns;
    let (finished, waited) = run()?;
    Ok(Ran { finished, waited, span: (begin, SystemClock.now().mono_ns) })
}

/// Writes down a round, and says whether everybody ended well. One where somebody failed is not a fast one.
fn record(round: &Round, to: &mut Measure) -> bool {
    let everybody = || round.builds.iter().chain(&round.agents);
    let bad: Vec<_> = everybody().filter_map(|ran| ran.finished.problem()).collect();
    if !bad.is_empty() {
        bad.into_iter().for_each(|problem| to.failed(problem));
        return false;
    }
    let time = |time: Duration| time.as_secs_f64() * 1e3;
    to.sample("wall_ms", Unit::Ms, time(round.wall));
    let cpu: Duration = everybody().map(|ran| ran.finished.user + ran.finished.system).sum();
    to.sample("cpu_all_ms", Unit::Ms, time(cpu));
    for ran in &round.builds {
        to.sample("build_wall_ms", Unit::Ms, ms(length(ran.span)));
        to.sample("queue_ms", Unit::Ms, time(ran.waited));
    }
    for ran in &round.agents {
        to.sample("agent_wall_ms", Unit::Ms, ms(length(ran.span)));
    }
    if !round.builds.is_empty() {
        compilers(&round.notes, to);
    }
    if !round.builds.is_empty() && !round.agents.is_empty() {
        let builds: Vec<_> = round.notes.iter().map(|note| (note.begin_ns, note.end_ns)).collect();
        let agents: Vec<_> = round.agents.iter().map(|ran| ran.span).collect();
        to.sample("agents_compilers_ms", Unit::Ms, ms(together(&builds, &agents)));
    }
    pressure(round.worst, round.swap, to);
    true
}

/// What the compilers and the linkers did in a round.
fn compilers(notes: &[Note], to: &mut Measure) {
    let linkers: Vec<_> = notes.iter().filter(|note| note.who == Who::Linker).collect();
    let mut compiling = Vec::new();
    for rustc in notes.iter().filter(|note| note.who == Who::Rustc) {
        // A number of a process can be used again, so the linker is also of the time of its rustc.
        let own = |note: &&&Note| {
            note.of == rustc.of && note.begin_ns >= rustc.begin_ns && note.end_ns <= rustc.end_ns
        };
        let its: Vec<_> = linkers.iter().filter(own).map(|note| (note.begin_ns, note.end_ns)).collect();
        let without = outside((rustc.begin_ns, rustc.end_ns), &its);
        to.sample("rustc_ms", Unit::Ms, ms(without.iter().map(|span| length(*span)).sum()));
        compiling.extend(without);
    }
    let linking: Vec<_> = linkers.iter().map(|note| (note.begin_ns, note.end_ns)).collect();
    for span in &linking {
        to.sample("linker_ms", Unit::Ms, ms(length(*span)));
    }
    to.sample("rustc_busy_ms", Unit::Ms, ms(busy(&compiling).0));
    to.sample("linker_busy_ms", Unit::Ms, ms(busy(&linking).0));
    to.sample("rustc_linker_ms", Unit::Ms, ms(together(&compiling, &linking)));
    to.sample("rustc_peak", Unit::Count, busy(&compiling).1 as f64);
    to.sample("linker_peak", Unit::Count, busy(&linking).1 as f64);
}

/// What it took alone, and which share more it took with the others there.
fn lost(alone: &[Ran], both: &[Ran], who: &str, to: &mut Measure) {
    let median = |all: &[Ran]| {
        let mut all: Vec<_> = all.iter().map(|ran| ms(length(ran.span))).collect();
        all.sort_by(f64::total_cmp);
        let middle = all.len() / 2;
        if all.len() % 2 == 1 { all[middle] } else { (all[middle - 1] + all[middle]) / 2.0 }
    };
    let (alone, both) = (median(alone), median(both));
    let (took, lost) = match who {
        "build" => ("build_alone_ms", "build_lost_ratio"),
        _ => ("agent_alone_ms", "agent_lost_ratio"),
    };
    to.sample(took, Unit::Ms, alone);
    if alone > 0.0 {
        to.sample(lost, Unit::Ratio, both / alone - 1.0);
    }
}

fn ms(nanoseconds: u64) -> f64 {
    nanoseconds as f64 / 1e6
}

fn length(span: Span) -> u64 {
    span.1.saturating_sub(span.0)
}

/// For how long there was at least one, and the most that there were at once. One that ends when another one begins was
/// not there with it.
fn busy(spans: &[Span]) -> (u64, usize) {
    let mut edges: Vec<(u64, bool)> =
        spans.iter().filter(|span| span.1 > span.0).flat_map(|span| [(span.0, true), (span.1, false)]).collect();
    edges.sort_unstable();
    let (mut all, mut now, mut peak, mut since) = (0, 0_usize, 0, 0);
    for (at, begins) in edges {
        if begins {
            if now == 0 {
                since = at;
            }
            now += 1;
            peak = peak.max(now);
        } else {
            now -= 1;
            if now == 0 {
                all += at - since;
            }
        }
    }
    (all, peak)
}

/// For how long there was at least one of each.
fn together(some: &[Span], others: &[Span]) -> u64 {
    let any: Vec<_> = some.iter().chain(others).copied().collect();
    busy(some).0 + busy(others).0 - busy(&any).0
}

/// What is left of a span without these, which are inside of it.
fn outside(span: Span, inside: &[Span]) -> Vec<Span> {
    let mut inside = inside.to_vec();
    inside.sort_unstable();
    let (mut left, mut at) = (Vec::new(), span.0);
    for (begin, end) in inside {
        if begin > at {
            left.push((at, begin));
        }
        at = at.max(end);
    }
    if span.1 > at {
        left.push((at, span.1));
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_that_several_share_counts_once() {
        assert_eq!(busy(&[]), (0, 0));
        assert_eq!(busy(&[(0, 10), (5, 20), (30, 31), (40, 40)]), (21, 2));
        assert_eq!(busy(&[(0, 10), (10, 20)]), (20, 1));
        assert_eq!(together(&[(0, 10), (20, 30)], &[(5, 25)]), 10);
        assert_eq!(together(&[(0, 10)], &[(10, 20)]), 0);
        assert_eq!(outside((0, 100), &[(50, 60), (10, 20), (15, 30)]), [(0, 10), (30, 50), (60, 100)]);
        assert_eq!(outside((0, 10), &[(0, 10)]), []);
    }

    #[test]
    fn the_linker_of_a_compilation_is_not_time_of_the_compiler() {
        let note = |who, of, begin: u64, end: u64| Note { who, of, begin_ns: begin * 1_000_000, end_ns: end * 1_000_000 };
        let notes = [
            note(Who::Linker, 1, 60, 90),
            note(Who::Rustc, 1, 0, 100),
            note(Who::Rustc, 2, 50, 80),
            // Another one had that number later.
            note(Who::Rustc, 1, 200, 210),
        ];
        let mut found = Measure::new("test");
        compilers(&notes, &mut found);
        let samples = |name: &str| found.metrics[name].samples.clone();
        assert_eq!((samples("rustc_ms"), samples("linker_ms")), (vec![70.0, 30.0, 10.0], vec![30.0]));
        // From 0 to 80, from 90 to 100 and from 200 to 210. The linker had the other compiler beside it until 80.
        assert_eq!((samples("rustc_busy_ms"), samples("linker_busy_ms")), (vec![100.0], vec![30.0]));
        assert_eq!(samples("rustc_linker_ms"), [20.0]);
        assert_eq!((samples("rustc_peak"), samples("linker_peak")), (vec![2.0], vec![1.0]));
    }
}
