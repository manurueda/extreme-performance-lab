//! What the queue is worth: the same commands at once, each on its own, and with turns and one jobserver.

use crate::client::{Ask, Start, lease};
use crate::server::{Server, Settings};
use anyhow::{Context, Result, bail};
use cc_host::{Finished, Sampler};
use clap::Args;
use lab_core::event::Pressure;
use lab_core::lab::Lab;
use lab_core::measure::{Measure, Unit};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How to ask it.
#[derive(Debug, Args)]
pub struct Options {
    /// How many at once.
    #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u32).range(1..=128))]
    copies: u32,
    /// How many times in each way. They take turns.
    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u32).range(1..=1000))]
    repeat: u32,
    /// How many processors each one keeps busy for sure.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=4096))]
    cpus: u32,
    /// How much memory each one may need.
    #[arg(long, default_value = "2G", value_parser = crate::cli::bytes)]
    memory: u64,
    /// What a shell does before each one, outside of the time, such as `rm -rf target-{copy}`.
    #[arg(long, value_name = "SCRIPT")]
    prepare: Option<String>,
    /// How long one command may take, in seconds.
    #[arg(long, default_value_t = 3600, value_parser = clap::value_parser!(u64).range(1..=86_400))]
    seconds: u64,
    /// The command, after `--`. `{copy}` is the number of the copy, so that each one can have a folder of its own.
    #[arg(last = true, required = true)]
    command: Vec<String>,
}

/// How one round went.
struct Round {
    wall: Duration,
    /// Each command, and how long it waited for its turn.
    all: Vec<(Finished, Duration)>,
    worst: Option<Pressure>,
    swap: Option<u64>,
}

/// Measures both ways, and prints a measure for each one. Whether every command ended well.
pub fn run(options: &Options, lab: &Lab) -> Result<bool> {
    let mut all = ["without", "with"].map(|queue| {
        Measure::new("resources.contention").label("queue", queue).label("copies", options.copies.to_string())
    });
    for round in 0..options.repeat {
        for turn in 0..2 {
            let with = (round + turn) % 2 == 1;
            let done = if with { with_turns(lab, |own| once(options, Some(own)))? } else { once(options, None)? };
            record(&done, &mut all[usize::from(with)]);
        }
    }
    for measure in &all {
        measure.print()?;
    }
    Ok(all.iter().all(|measure| measure.failures.is_empty()))
}

/// With a server of its own, so that what others do in the real one does not count.
pub(crate) fn with_turns<T>(lab: &Lab, run: impl FnOnce(&Lab) -> Result<T>) -> Result<T> {
    let folder = Private::new()?;
    let own = Lab::open(&folder.0)?;
    let settings = Settings { folder: own.sockets(), events: None, ..Settings::of(lab) };
    let sockets = settings.folder.clone();
    let Some(server) = Server::bind(settings)? else { bail!("somebody else has a new folder of ours") };
    let stopper = server.stopper();
    let thread = std::thread::spawn(move || server.run());
    let done = run(&own);
    stopper.stop();
    let ended = thread.join();
    // It is ours, and new: its name has the fingerprint of a folder that nobody else has.
    let _ = std::fs::remove_dir_all(&sockets);
    ended.map_err(|_| anyhow::anyhow!("the server panicked"))??;
    done
}

/// A folder that nobody else has, and that goes with this.
pub(crate) struct Private(pub(crate) std::path::PathBuf);

impl Private {
    pub(crate) fn new() -> Result<Self> {
        let path = std::env::temp_dir().join(format!("cc-contention-{}", lab_core::RunId::fresh()));
        std::fs::create_dir(&path).with_context(|| format!("{}", path.display()))?;
        Ok(Self(path))
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// All the copies at once. With a lab, each one waits for its turn there.
fn once(options: &Options, lab: Option<&Lab>) -> Result<Round> {
    let limit = Duration::from_secs(options.seconds);
    if let Some(script) = &options.prepare {
        prepare(script, options.copies, limit)?;
    }
    let over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let watcher = scope.spawn(|| watch(&over));
        let began = Instant::now();
        let copies: Vec<_> =
            (0..options.copies).map(|copy| scope.spawn(move || each(options, copy, lab, limit))).collect();
        let all: Vec<_> = copies
            .into_iter()
            .map(|copy| copy.join().unwrap_or_else(|_| Err(anyhow::anyhow!("a thread of ours panicked"))))
            .collect();
        let wall = began.elapsed();
        over.store(true, Ordering::Relaxed);
        let (worst, swap) = watcher.join().unwrap_or_default();
        Ok(Round { wall, all: all.into_iter().collect::<Result<_>>()?, worst, swap })
    })
}

/// What a shell does before each copy.
pub(crate) fn prepare(script: &str, copies: u32, limit: Duration) -> Result<()> {
    for copy in 0..copies {
        let mut command = Command::new("sh");
        command.arg("-c").arg(numbered(script, copy)).stdin(Stdio::null()).stdout(Stdio::null());
        if let Some(problem) = cc_host::measure(command, Some(limit)).context("sh")?.problem() {
            bail!("the preparation of copy {copy} {problem}");
        }
    }
    Ok(())
}

fn each(options: &Options, copy: u32, lab: Option<&Lab>, limit: Duration) -> Result<(Finished, Duration)> {
    let words: Vec<String> = options.command.iter().map(|word| numbered(word, copy)).collect();
    let turn = lab.map(|lab| Turn { lab, cpus: options.cpus, memory: options.memory, label: format!("copy {copy}") });
    one(&words, turn, limit, |_| ())
}

/// The turn that a command waits for.
pub(crate) struct Turn<'a> {
    pub(crate) lab: &'a Lab,
    pub(crate) cpus: u32,
    pub(crate) memory: u64,
    pub(crate) label: String,
}

/// Runs a command, after its turn if it needs one, and says how long it waited for it.
pub(crate) fn one(
    words: &[String],
    turn: Option<Turn<'_>>,
    limit: Duration,
    set_up: impl FnOnce(&mut Command),
) -> Result<(Finished, Duration)> {
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Whatever turn or jobserver we have ourselves is not for them.
    for name in ["CARGO_MAKEFLAGS", "MAKEFLAGS", "MFLAGS", crate::client::INSIDE] {
        command.env_remove(name);
    }
    set_up(&mut command);
    let Some(Turn { lab, cpus, memory, label }) = turn else {
        return Ok((cc_host::measure(command, Some(limit)).context(words[0].clone())?, Duration::ZERO));
    };
    let ask = Ask { cpus, memory_bytes: memory, label, ..Ask::default() };
    let mut turn = lease(lab, &ask, &Start::Never, |_, _| ())?;
    let waited = turn.waited;
    turn.prepare(&mut command);
    let finished = cc_host::measure_with(command, Some(limit), |pid| turn.started(pid)).context(words[0].clone())?;
    turn.finish(finished.exit_code);
    Ok((finished, waited))
}

pub(crate) fn numbered(text: &str, copy: u32) -> String {
    text.replace("{copy}", &copy.to_string())
}

/// The worst that the memory gets, and the most that is in swap.
pub(crate) fn watch(over: &AtomicBool) -> (Option<Pressure>, Option<u64>) {
    let mut sampler = Sampler::new(".");
    let (mut worst, mut swap) = (None, None);
    let mut next = Instant::now();
    loop {
        if Instant::now() >= next {
            let sample = sampler.sample();
            worst = worst.max(sample.memory_pressure);
            swap = swap.max(sample.swap_used_bytes);
            next = Instant::now() + Duration::from_millis(500);
        }
        if over.load(Ordering::Relaxed) {
            return (worst, swap);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn record(round: &Round, to: &mut Measure) {
    let bad: Vec<_> = round.all.iter().filter_map(|(finished, _)| finished.problem()).collect();
    if !bad.is_empty() {
        // A round where somebody failed is not a fast one.
        bad.into_iter().for_each(|problem| to.failed(problem));
        return;
    }
    let ms = |time: Duration| time.as_secs_f64() * 1e3;
    to.sample("wall_ms", Unit::Ms, ms(round.wall));
    let cpu: Duration = round.all.iter().map(|(finished, _)| finished.user + finished.system).sum();
    to.sample("cpu_all_ms", Unit::Ms, ms(cpu));
    for (finished, waited) in &round.all {
        to.sample("copy_wall_ms", Unit::Ms, ms(finished.wall));
        to.sample("queue_ms", Unit::Ms, ms(*waited));
    }
    pressure(round.worst, round.swap, to);
}

/// How short of memory the machine was.
pub(crate) fn pressure(worst: Option<Pressure>, swap: Option<u64>, to: &mut Measure) {
    if let Some(worst) = worst {
        let level = match worst {
            Pressure::Normal => 0.0,
            Pressure::Warning => 1.0,
            Pressure::Critical => 2.0,
        };
        to.sample("memory_pressure_worst", Unit::Count, level);
    }
    if let Some(swap) = swap {
        to.sample("swap_used_bytes", Unit::Bytes, swap as f64);
    }
}
