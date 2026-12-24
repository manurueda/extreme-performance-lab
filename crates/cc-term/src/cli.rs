//! What can be asked for in the command line.

use crate::inside;
use crate::probe::{latency, mux, render as light, scale, shells, terminals};
use crate::pty::Session;
use crate::recording::{Recorder, Recording};
use crate::relay;
use crate::render::{Options, Renderer, Start};
use crate::replay::{Pace, Ready};
use crate::report::show;
use crate::rng::Rng;
use crate::sanitize::Sanitizer;
use crate::screen::{Role, Screen};
use crate::signals;
use crate::synth::{self, Kind, Length};
use crate::tty::{Outer, Question};
use crate::{Size, probe::DIFFERENT};
use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use lab_core::measure::{Measure, Unit};
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus};
use std::time::{Duration, Instant};

#[derive(Parser)]
#[command(
    name = "cc-term",
    version,
    about = "Records, replays and measures terminals, shells and multiplexers, and draws only what changed"
)]
struct Cli {
    /// Answer with JSON, one object for each line
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    what: What,
}

#[derive(Subcommand)]
enum What {
    /// Run a program and write down what it writes to the terminal, with its times. The file has the text itself
    Record(Record),
    /// Make a recording that says nothing of what it said, and can be shared
    Sanitize {
        /// The recording
        from: PathBuf,
        /// The new file
        to: PathBuf,
        /// Write over a file that is there
        #[arg(long)]
        force: bool,
    },
    /// Make a recording that nobody recorded, from a seed
    Synth(Synth),
    /// Write a recording to this terminal, and say how long it took to read it
    Replay(Replay),
    /// Run a program, or read what one writes, and give this terminal only what changed
    Render(Render),
    /// Measure something
    #[command(subcommand)]
    Probe(Probe),
    /// What a probe runs inside of the terminal that it measures
    #[command(hide = true)]
    Inside {
        /// What to do
        job: PathBuf,
    },
}

#[derive(Args)]
struct Record {
    /// The new file (asciicast v2)
    #[arg(short, long)]
    output: PathBuf,
    /// Write over a file that is there
    #[arg(long)]
    force: bool,
    /// How large the terminal is, if it is not the one of this one: COLUMNSxROWS
    #[arg(long)]
    size: Option<Size>,
    /// The program and what it is told
    #[arg(last = true, required = true)]
    command: Vec<OsString>,
}

#[derive(Args)]
struct Synth {
    /// The new file
    #[arg(short, long)]
    output: PathBuf,
    /// Write over a file that is there
    #[arg(long)]
    force: bool,
    /// What it looks like: spinner, redraw, diff, log, wide, session
    #[arg(long, default_value = "session")]
    kind: Kind,
    /// Always the same recording for the same number
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// COLUMNSxROWS
    #[arg(long, default_value_t = Size::USUAL)]
    size: Size,
    /// How long it is, in seconds
    #[arg(long, default_value_t = 30.0, conflicts_with = "bytes")]
    seconds: f64,
    /// Or how many bytes it has
    #[arg(long)]
    bytes: Option<usize>,
}

#[derive(Args)]
struct Replay {
    /// The recording
    file: PathBuf,
    /// As fast as the terminal takes it, and not at its own pace
    #[arg(long)]
    max: bool,
    /// So many times faster than it was
    #[arg(long, default_value_t = 1.0, conflicts_with = "max")]
    speed: f64,
    /// How many times
    #[arg(long, default_value_t = 1)]
    times: u32,
}

#[derive(Args)]
struct Render {
    /// How many times it draws in a second, at most
    #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u32).range(1..=1000))]
    fps: u32,
    /// How many lines that scroll away at once go to the history of the terminal
    #[arg(long, default_value_t = 10_000)]
    history: usize,
    /// Keep the screen and draw nothing. It is printed as text in the end
    #[arg(long)]
    headless: bool,
    /// How large the terminal is, if there is none: COLUMNSxROWS
    #[arg(long)]
    size: Option<Size>,
    /// Say in the end what went in and what came out, on standard error
    #[arg(long)]
    stats: bool,
    /// The program and what it is told. Without it, standard input is read
    #[arg(last = true)]
    command: Vec<OsString>,
}

#[derive(Subcommand)]
enum Probe {
    /// How long each shell takes to start and end
    Shells {
        /// Rounds that do not count
        #[arg(long, default_value_t = 10)]
        warmup: u32,
        /// Rounds that count
        #[arg(long, default_value_t = 50)]
        rounds: u32,
        /// Also as they start for you, with all your configuration
        #[arg(long)]
        interactive: bool,
        /// For the order. Without it, a new one
        #[arg(long)]
        seed: Option<u64>,
    },
    /// How long this terminal takes to answer
    Latency {
        /// How many questions of each kind
        #[arg(long, default_value_t = 100)]
        times: u32,
        /// For the order. Without it, a new one
        #[arg(long)]
        seed: Option<u64>,
    },
    /// Each terminal that is installed, with the same recording. It opens windows
    Terminals {
        /// Yes, open windows. They take the keyboard, so do not type until it is over
        #[arg(long)]
        open_windows: bool,
        /// How many times each one is started
        #[arg(long, default_value_t = 5)]
        rounds: u32,
        /// How many times the recording is written each time
        #[arg(long, default_value_t = 3)]
        times: u32,
        /// How many questions of each kind
        #[arg(long, default_value_t = 50)]
        round_trips: u32,
        /// Only these: ghostty, rio, tern, tern-stencil, alacritty, apple-terminal
        #[arg(long, value_delimiter = ',')]
        only: Vec<String>,
        #[command(flatten)]
        source: Source,
    },
    /// The same output without a multiplexer, in tmux and in Zellij, seen and hidden
    Mux {
        /// How many times each one is started
        #[arg(long, default_value_t = 5)]
        rounds: u32,
        /// How many times the recording is written each time
        #[arg(long, default_value_t = 3)]
        times: u32,
        /// How many questions of each kind
        #[arg(long, default_value_t = 50)]
        round_trips: u32,
        /// How long each start can take, in seconds. After that it is ended, and it is a failure
        #[arg(long, default_value_t = 60.0)]
        limit_seconds: f64,
        #[command(flatten)]
        source: Source,
    },
    /// More and more terminals at once, until the computer has no more to give
    Scale {
        /// How many at once, one after another, such as 1,2,5
        #[arg(long, value_delimiter = ',', conflicts_with = "until")]
        terminals: Vec<usize>,
        /// Or 1, 2, 5, 10, 25, 50, 100 and on, until this many
        #[arg(long, default_value_t = 10_000)]
        until: usize,
        /// How long each level lasts, in seconds
        #[arg(long, default_value_t = 10.0)]
        seconds: f64,
        /// It is too much if one of 20 moments is later than this, in milliseconds
        #[arg(long, default_value_t = 50.0)]
        late_ms: f64,
        /// COLUMNSxROWS
        #[arg(long, default_value_t = Size::USUAL)]
        size: Size,
        /// For the sessions
        #[arg(long, default_value_t = 1)]
        seed: u64,
    },
    /// What the light renderer saves, and what it costs
    Render {
        /// How many times each
        #[arg(long, default_value_t = 5)]
        times: u32,
        /// How many times it draws in a second, at most
        #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u32).range(1..=1000))]
        fps: u32,
        /// How many lines that scroll away at once go to the history of the terminal
        #[arg(long, default_value_t = 10_000)]
        history: usize,
        #[command(flatten)]
        source: Source,
    },
}

/// Where the output comes from.
#[derive(Args)]
struct Source {
    /// A recording, instead of one that is made
    #[arg(long)]
    recording: Option<PathBuf>,
    /// For what is made, and for the order. Without it, a new one
    #[arg(long)]
    seed: Option<u64>,
    /// How many bytes to make
    #[arg(long, default_value_t = 5_000_000)]
    bytes: usize,
}

impl Source {
    fn seed(&self) -> u64 {
        self.seed.unwrap_or_else(Rng::fresh_seed)
    }

    fn recording(&self, seed: u64) -> Result<Recording> {
        match &self.recording {
            Some(path) => Ok(Recording::read(path)?),
            None => Ok(synth::recording(Kind::Session, seed, Size::USUAL, Length::bytes(self.bytes))),
        }
    }
}

/// Reads the command line and does it.
pub fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = signals::watch().context("signals cannot be caught").and_then(|()| run(cli));
    match (signals::stopped(), result) {
        (Some(signal), _) => ExitCode::from(128 + (signal & 0x7f) as u8),
        (None, Ok(code)) => code,
        (None, Err(problem)) => {
            eprintln!("cc-term: {problem:#}");
            ExitCode::from(2)
        }
    }
}

/// What was asked for was done, and the answer is no.
const NO: ExitCode = ExitCode::FAILURE;

fn run(cli: Cli) -> Result<ExitCode> {
    let json = cli.json;
    match cli.what {
        What::Record(record) => return self::record(&record),
        What::Sanitize { from, to, force } => {
            let recording = Recording::read(&from)?;
            let clean = Sanitizer::new().context("there is no key")?.recording(&recording);
            save(&clean, &to, force)?;
            eprintln!(
                "{}: letters and numbers were replaced. Look at it before you share it: signs, times, colours and how long each word is are the same.",
                to.display()
            );
        }
        What::Synth(synth) => {
            let time = Duration::try_from_secs_f64(synth.seconds).context("that is not a time")?;
            let length = synth.bytes.map_or(Length::time(time), Length::bytes);
            let recording = synth::recording(synth.kind, synth.seed, synth.size, length);
            save(&recording, &synth.output, synth.force)?;
        }
        What::Replay(replay) => self::replay(&replay, json)?,
        What::Render(render) => return self::render(&render),
        What::Probe(probe) => return self::probe(probe, json),
        What::Inside { job } => inside::run(&job).with_context(|| job.display().to_string())?,
    }
    Ok(ExitCode::SUCCESS)
}

/// A new file that only its owner can read.
fn create(path: &Path, force: bool) -> Result<File> {
    if force {
        match std::fs::remove_file(path) {
            Err(problem) if problem.kind() != io::ErrorKind::NotFound => {
                return Err(problem).with_context(|| path.display().to_string());
            }
            _ => {}
        }
    }
    lab_core::private::private_file(path).map_err(|problem| match problem.kind() {
        io::ErrorKind::AlreadyExists => anyhow::anyhow!("{} is there already. --force writes over it", path.display()),
        _ => anyhow::Error::from(problem).context(path.display().to_string()),
    })
}

fn save(recording: &Recording, path: &Path, force: bool) -> Result<()> {
    let file = io::BufWriter::with_capacity(1 << 16, create(path, force)?);
    recording.write(file).with_context(|| path.display().to_string())
}

/// This terminal, if there is one and somebody can type in it.
fn for_a_person() -> Option<Outer> {
    (io::stdin().is_terminal() && io::stdout().is_terminal()).then(Outer::open).flatten()
}

fn start(command: &[OsString], size: Size) -> Result<Session> {
    let (program, args) = command.split_first().context("which program?")?;
    Session::start(Command::new(program).args(args), size).with_context(|| program.to_string_lossy().into_owned())
}

/// Ends as the program that ran inside did.
fn as_it_ended(status: ExitStatus) -> ExitCode {
    use std::os::unix::process::ExitStatusExt;
    let code = status.code().or_else(|| status.signal().map(|signal| 128 + signal)).unwrap_or(1);
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

fn to_stdout(bytes: &[u8]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(bytes)?;
    out.flush()
}

fn record(record: &Record) -> Result<ExitCode> {
    let mut outer = for_a_person();
    let size = record.size.or_else(|| outer.as_ref().and_then(Outer::size)).unwrap_or(Size::USUAL);
    let file = create(&record.output, record.force)?;
    eprintln!(
        "{}: it will have everything that the program writes, as it is: code, names, and any key that is shown. What is typed is not recorded, but what the program shows of it is. `cc-term sanitize` makes one that can be shared.",
        record.output.display()
    );
    let mut session = start(&record.command, size)?;
    let mut recorder = Recorder::start(file, size, outer.is_none())?;
    if let Some(outer) = &mut outer {
        outer.raw()?;
    }
    // With a size of its own, the one of this terminal is not for the program.
    let status = relay::run(&mut session, outer.as_ref(), &mut recorder, &mut to_stdout)?;
    drop(outer);
    let (bytes, wrong) = (recorder.bytes, recorder.wrong_letters());
    recorder.end().with_context(|| record.output.display().to_string())?;
    eprintln!("{}: {bytes} bytes", record.output.display());
    if wrong > 0 {
        eprintln!("{wrong} times there was something that is not UTF-8, and the file has a mark there instead");
    }
    Ok(as_it_ended(status))
}

fn replay(replay: &Replay, json: bool) -> Result<()> {
    let ready = Ready::new(&Recording::read(&replay.file)?);
    let mut outer = Outer::open().context("there is no terminal here to write to")?;
    if replay.speed.is_nan() || replay.speed <= 0.0 {
        bail!("a speed is more than zero");
    }
    let pace = if replay.max { Pace::Fast } else { Pace::Own(replay.speed) };
    let mut measure = Measure::new("term.replay").label("pace", if replay.max { "max" } else { "own" });
    let has = outer.size();
    if has != Some(ready.size) {
        let has = has.map_or("does not say its size".to_owned(), |size| format!("has {size}"));
        measure
            .notes
            .push(format!("The recording is for {} and this terminal {has}, so it is not the same work.", ready.size));
    }
    outer.raw()?;
    for _ in 0..replay.times {
        let played = ready.play(&outer, pace)?;
        measure.sample("drain_ms", Unit::Ms, inside::millis(played.took));
        measure.sample("written_bytes", Unit::Bytes, played.bytes as f64);
        if replay.max {
            let speed = played.bytes as f64 / played.took.as_secs_f64().max(1e-9);
            measure.sample("throughput_bytes_per_s", Unit::BytesPerSecond, speed);
        }
        played.late.iter().for_each(|late| measure.sample("late_ms", Unit::Ms, inside::millis(*late)));
        played.round_trips.iter().for_each(|trip| measure.sample("round_trip_ms", Unit::Ms, inside::millis(*trip)));
    }
    drop(outer);
    measure.notes.push("Until the terminal had read everything. It does not mean that it had drawn it.".into());
    Ok(show(&measure, json)?)
}

/// Where the cursor of this terminal is, to draw below what is there.
fn where_to_start(outer: &Outer) -> Start {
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

fn render(render: &Render) -> Result<ExitCode> {
    let mut outer = if render.headless { None } else { Outer::open().filter(|_| io::stdout().is_terminal()) };
    let size = outer.as_ref().and_then(Outer::size).or(render.size).unwrap_or(Size::USUAL);
    let role = match (render.headless, render.command.is_empty()) {
        (true, _) => Role::Alone,
        (false, false) if outer.is_none() => Role::Instead,
        (false, false) => Role::Between,
        (false, true) => Role::Filter,
    };
    let history = if render.headless { 0 } else { render.history };
    let options = Options { frames_per_second: render.fps, history, role };
    let mut start = Start::Clean;
    if let Some(outer) = &mut outer {
        outer.raw()?;
        start = where_to_start(outer);
        if render.command.is_empty() {
            // Whoever writes to us may want to ask for a password.
            outer.restore();
        }
    }
    if render.headless {
        return headless(render, size);
    }
    let mut renderer = Renderer::new(size, start, options);
    let code = if render.command.is_empty() {
        filter(&mut renderer, outer.as_ref())?;
        ExitCode::SUCCESS
    } else {
        let mut session = self::start(&render.command, size)?;
        let keys = outer.as_ref().filter(|_| io::stdin().is_terminal());
        as_it_ended(relay::run(&mut session, keys, &mut renderer, &mut to_stdout)?)
    };
    drop(outer);
    if render.stats {
        tell_stats(&renderer);
    }
    Ok(code)
}

fn tell_stats(renderer: &Renderer) {
    let counts = renderer.counts();
    eprintln!(
        "{} bytes in, {} bytes out, {} frames, {} lines left out of the history",
        counts.bytes_in,
        counts.bytes_out,
        counts.frames,
        renderer.lost_lines()
    );
    for (what, count) in renderer.screen().dropped() {
        eprintln!("{count} times it was asked for something that it does not do: {what:?}");
    }
}

/// From standard input to standard output.
fn filter(renderer: &mut Renderer, outer: Option<&Outer>) -> Result<()> {
    let (send, receive) = std::sync::mpsc::sync_channel::<Vec<u8>>(16);
    // It is not waited for: it ends when its input does, or with us.
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        let mut piece = vec![0; 1 << 16];
        while let Ok(count) = input.read(&mut piece) {
            if count == 0 || send.send(piece[..count].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut out = Vec::new();
    while signals::stopped().is_none() {
        let now = Instant::now();
        let wait = renderer.due().map_or(Duration::from_millis(100), |due| due.saturating_duration_since(now));
        use std::sync::mpsc::RecvTimeoutError;
        match receive.recv_timeout(wait.min(Duration::from_millis(100))) {
            Ok(bytes) => renderer.feed(&bytes, Instant::now(), &mut out),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let now = Instant::now();
        if signals::take_resized()
            && let Some(size) = outer.and_then(Outer::size)
        {
            renderer.resize(size, now);
        }
        if renderer.due().is_some_and(|due| due <= now) {
            renderer.draw(now, &mut out);
        }
        to_stdout(&out)?;
        out.clear();
    }
    renderer.finish(Instant::now(), &mut out);
    Ok(to_stdout(&out)?)
}

/// Only keeps the screen, and prints it in the end.
fn headless(render: &Render, size: Size) -> Result<ExitCode> {
    struct Hidden(Screen, u64);

    impl relay::Through for Hidden {
        fn output(&mut self, bytes: &[u8], _now: Instant, _out: &mut Vec<u8>) -> io::Result<()> {
            self.0.feed(bytes);
            self.1 += bytes.len() as u64;
            Ok(())
        }

        fn answers(&mut self) -> Vec<u8> {
            self.0.take_answers()
        }
    }

    let mut hidden = Hidden(Screen::new(render.size.unwrap_or(size)), 0);
    let code = if render.command.is_empty() {
        let mut piece = vec![0; 1 << 16];
        let mut input = io::stdin().lock();
        loop {
            match input.read(&mut piece) {
                Ok(0) => break,
                Ok(count) => relay::Through::output(&mut hidden, &piece[..count], Instant::now(), &mut Vec::new())?,
                Err(problem) if problem.kind() == io::ErrorKind::Interrupted && signals::stopped().is_none() => {}
                Err(problem) => return Err(problem).context("standard input"),
            }
        }
        ExitCode::SUCCESS
    } else {
        let mut session = start(&render.command, hidden.0.size())?;
        as_it_ended(relay::run(&mut session, None, &mut hidden, &mut |_| Ok(()))?)
    };
    let Hidden(screen, bytes) = hidden;
    to_stdout(format!("{}\n", screen.text()).as_bytes())?;
    if render.stats {
        eprintln!("{bytes} bytes in, nothing drawn, {} bytes of screens", screen.memory_bytes());
        for (what, count) in screen.dropped() {
            eprintln!("{count} times it was asked for something that it does not do: {what:?}");
        }
    }
    Ok(code)
}

fn show_all(measures: &[Measure], json: bool) -> Result<()> {
    Ok(measures.iter().try_for_each(|measure| show(measure, json))?)
}

fn tell_missing(missing: &[String]) {
    for name in missing {
        eprintln!("{name}: not installed, so it is left out");
    }
}

/// No, if not one of them has anything.
fn answer(measures: &[Measure]) -> ExitCode {
    if measures.iter().all(|measure| measure.metrics.is_empty()) { NO } else { ExitCode::SUCCESS }
}

fn probe(probe: Probe, json: bool) -> Result<ExitCode> {
    match probe {
        Probe::Shells { warmup, rounds, interactive, seed } => {
            let seed = seed.unwrap_or_else(Rng::fresh_seed);
            let (measures, missing) = shells::measure(&shells::Options { warmup, rounds, interactive, seed })?;
            tell_missing(&missing);
            show_all(&measures, json)?;
            Ok(answer(&measures))
        }
        Probe::Latency { times, seed } => {
            let mut outer = Outer::open().context("there is no terminal here to ask")?;
            outer.raw()?;
            let mut rng = Rng::new(seed.unwrap_or_else(Rng::fresh_seed));
            let measures = latency::measure(&outer, times, &mut rng)?;
            drop(outer);
            show_all(&measures, json)?;
            Ok(answer(&measures))
        }
        Probe::Terminals { open_windows, rounds, times, round_trips, only, source } => {
            let (found, missing) = terminals::find();
            let known: Vec<&str> = found.iter().map(|one| one.kind.name()).chain(missing.iter().copied()).collect();
            if let Some(wrong) = only.iter().find(|only| !known.contains(&only.as_str())) {
                bail!("{wrong:?} is none of these: {}", known.join(", "));
            }
            if !open_windows {
                let names: Vec<&str> = found.iter().map(|one| one.kind.name()).collect();
                eprintln!(
                    "It opens a window of each terminal {rounds} times, and they take the keyboard for some seconds. Nothing was done. With --open-windows it is.\nInstalled: {}. Not installed: {}.",
                    if names.is_empty() { "none".into() } else { names.join(", ") },
                    if missing.is_empty() { "none".into() } else { missing.join(", ") }
                );
                return Ok(ExitCode::SUCCESS);
            }
            let seed = source.seed();
            let options = terminals::Options { rounds, times, round_trips, only, seed };
            let (measures, left_out) = terminals::measure(&source.recording(seed)?, &options)?;
            left_out.iter().for_each(|why| eprintln!("left out: {why}"));
            show_all(&measures, json)?;
            Ok(answer(&measures))
        }
        Probe::Mux { rounds, times, round_trips, limit_seconds, source } => {
            let limit = Duration::try_from_secs_f64(limit_seconds).context("that is not a time")?;
            let seed = source.seed();
            let options = mux::Options { rounds, times, round_trips, limit, seed };
            let (measures, missing) = mux::measure(&source.recording(seed)?, &options)?;
            tell_missing(&missing);
            show_all(&measures, json)?;
            Ok(answer(&measures))
        }
        Probe::Scale { terminals, until, seconds, late_ms, size, seed } => {
            let levels = if terminals.is_empty() { scale::Options::levels_until(until) } else { terminals };
            if levels.contains(&0) {
                bail!("a level has one terminal or more");
            }
            let options = scale::Options {
                levels,
                time: Duration::try_from_secs_f64(seconds).context("that is not a time")?,
                size,
                late: Duration::try_from_secs_f64(late_ms / 1e3).context("that is not a time")?,
                seed,
            };
            match scale::measure(&options, &mut |measure| show(measure, json))? {
                Some(sign) => eprintln!("There is no more: {sign}."),
                None => eprintln!("It could have been more: nothing said that it was too much."),
            }
            Ok(ExitCode::SUCCESS)
        }
        Probe::Render { times, fps, history, source } => {
            let options = Options { frames_per_second: fps, history, role: Role::Between };
            let recordings = match &source.recording {
                Some(_) => vec![("yours", source.recording(0)?)],
                None => {
                    let seed = source.seed();
                    eprintln!("Made with the seed {seed}.");
                    let make = |kind| synth::recording(kind, seed, Size::USUAL, Length::bytes(source.bytes));
                    Kind::ALL.map(|kind| (kind.name(), make(kind))).into()
                }
            };
            let mut code = ExitCode::SUCCESS;
            for (name, recording) in recordings {
                if signals::stopped().is_some() {
                    break;
                }
                let measures = light::measure(name, &recording, options, times)?;
                if measures.iter().any(|measure| measure.failures.contains_key(DIFFERENT)) {
                    code = NO;
                }
                show_all(&measures, json)?;
            }
            Ok(code)
        }
    }
}
