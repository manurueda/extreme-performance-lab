//! The command line of `cc-profiler`.

use anyhow::Context as _;
use cc_host::{Sampler, TreeSampler};
use cc_profiler::otlp::{self, Receiver};
use cc_profiler::overhead::is_stream;
use cc_profiler::stream::{Parser as Stream, Time};
use cc_profiler::{Launch, Recorder, hook, launch, overhead, setup};
use clap::{Parser, Subcommand};
use lab_core::event::{Body, Event, RunStarted, Source};
use lab_core::folder::{Folder, Kind};
use lab_core::lab::Lab;
use lab_core::private::Sealer;
use lab_core::{Clock, RunId, SystemClock};
use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, IsTerminal as _, Read, Write as _};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;
use tokio::signal::unix::{SignalKind, signal};

/// Collects what Claude Code does from its stream, its hooks, its telemetry and the machine, into one file of events.
#[derive(Parser)]
#[command(version)]
struct Arguments {
    /// Where the lab is. Without it, the nearest folder above with a lab.toml.
    #[arg(long, global = true, value_name = "FOLDER")]
    lab: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Runs a command and writes down everything that can be seen of it. It ends with what the command ends with.
    Run {
        /// Where to write. Without it, events.jsonl in the folder of the run, inside of the lab.
        #[arg(long)]
        events: Option<PathBuf>,
        /// The name of the run. Without it, a new one.
        #[arg(long)]
        run_id: Option<String>,
        /// Also gives Claude Code our hooks for this run, with --settings.
        #[arg(long)]
        hooks: bool,
        /// Does not ask for telemetry.
        #[arg(long)]
        no_telemetry: bool,
        /// Sends the telemetry on to this receiver too, without what is private.
        #[arg(long, value_name = "URL")]
        forward: Option<reqwest::Url>,
        /// How often to look at the program, in milliseconds. The machine is looked at four times less. 0 is never.
        #[arg(long, value_name = "MS", default_value_t = 250)]
        every: u64,
        /// How long it may take, in seconds.
        #[arg(long, value_name = "SECONDS")]
        limit: Option<u64>,
        /// The command.
        #[arg(last = true, required = true)]
        command: Vec<OsString>,
    },
    /// Gets the telemetry of every Claude Code that sends it here, until somebody stops it.
    Serve {
        /// Where to listen, on this computer.
        #[arg(long, default_value = "127.0.0.1:4318")]
        listen: SocketAddr,
        /// Sends it on to this receiver too, without what is private.
        #[arg(long, value_name = "URL")]
        forward: Option<reqwest::Url>,
        /// Where to write. Without it, data/telemetry.jsonl in the lab.
        #[arg(long)]
        events: Option<PathBuf>,
    },
    /// For Claude Code: reads what it tells a hook and writes it down. It says nothing, and always ends with 0.
    Hook {
        /// Where to write. Without it, where CC_LAB_EVENTS says, or data/hooks.jsonl in the lab.
        #[arg(long)]
        events: Option<PathBuf>,
    },
    /// Prints the settings that make Claude Code start our hook. It changes no file.
    Hooks {
        /// Where the hooks have to write.
        #[arg(long)]
        events: Option<PathBuf>,
    },
    /// Prints the variables that make Claude Code send its telemetry, for a shell. It changes no file.
    Env {
        /// Where the receiver is.
        #[arg(long, default_value = "http://127.0.0.1:4318")]
        endpoint: String,
        /// Looks instead at whether the installed Claude Code knows them, and the hooks. It ends with 1 if not.
        #[arg(long)]
        check: bool,
        /// Which Claude Code to look at.
        #[arg(long, default_value = "claude")]
        claude: OsString,
        /// Says it as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Reads a stream that somebody kept, and prints its events.
    Parse {
        /// The file, or - for standard input.
        file: PathBuf,
    },
    /// Prints how the machine is, and a program if you say which one.
    Sample {
        /// The number of its process.
        #[arg(long)]
        pid: Option<u32>,
        /// How often, in milliseconds.
        #[arg(long, value_name = "MS", default_value_t = 1000)]
        every: u64,
        /// How many times. Without it, until somebody stops it.
        #[arg(long)]
        count: Option<u64>,
    },
    /// Measures what measuring costs.
    Probe {
        #[command(subcommand)]
        what: Probe,
    },
}

#[derive(Subcommand)]
enum Probe {
    /// A command with and without each source, taking turns.
    Overhead {
        /// How many times each one.
        #[arg(long, default_value_t = 10)]
        rounds: u32,
        /// How long each one may take, in seconds.
        #[arg(long, value_name = "SECONDS", default_value_t = 600)]
        limit: u64,
        /// The command.
        #[arg(last = true, required = true)]
        command: Vec<OsString>,
    },
    /// One start of our hook.
    Hook {
        /// How many times.
        #[arg(long, default_value_t = 50)]
        rounds: u32,
    },
}

fn main() -> ExitCode {
    // Before anything else. With 2, as an argument that is wrong, it would stop what Claude Code was going to do.
    if std::env::args_os().nth(1).is_some_and(|first| first == "hook") {
        be_a_hook();
    }
    let done = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(anyhow::Error::from)
        .and_then(|runtime| {
            let done = runtime.block_on(run(Arguments::parse()));
            // Somebody may still be reading standard input, and nobody waits for that.
            runtime.shutdown_background();
            done
        });
    match done {
        Ok(code) => code,
        Err(problem) => {
            eprintln!("cc-profiler: {problem:#}");
            ExitCode::from(2)
        }
    }
}

/// Whatever happens in here, it ends with 0, soon, and without a word.
fn be_a_hook() -> ! {
    let heard = SystemClock.now();
    std::panic::set_hook(Box::new(|_| {}));
    // Somebody waits. If the disk does not answer, one event is lost.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(2));
        std::process::exit(0);
    });
    let _ = std::panic::catch_unwind(|| -> anyhow::Result<()> {
        // As a help for whoever tries it by hand, but never with another end.
        let arguments = Arguments::try_parse()?;
        let Command::Hook { events } = arguments.command else { return Ok(()) };
        let variable = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
        let mut input = Vec::new();
        std::io::stdin().lock().take(32 << 20).read_to_end(&mut input)?;
        let input = serde_json::from_slice(&input)?;
        let events = events.or_else(|| variable(setup::EVENTS).map(PathBuf::from));
        let key = variable(setup::KEY).map(PathBuf::from);
        let (events, key) = match (events, key) {
            (Some(events), Some(key)) => (events, key),
            (events, key) => {
                let lab = Lab::find(arguments.lab.as_deref())?;
                let events = events.map_or_else(|| of_the_lab(&lab, "data", "hooks.jsonl"), Ok)?;
                (events, key.map_or_else(|| of_the_lab(&lab, "private", "seal.key"), Ok)?)
            }
        };
        let sealer = Sealer::open(&key).ok();
        let said = hook::events(&input, heard, sealer.as_ref());
        if !said.is_empty() {
            let name = |name: &str| variable(name).and_then(|value| value.into_string().ok());
            let host = name(setup::HOST).map(Into::into).or_else(cc_host::host_id);
            Recorder::open(events, name(setup::RUN).map(Into::into), host)?.record_all(said)?;
        }
        Ok(())
    });
    std::process::exit(0)
}

/// A file of the lab for a hook, that works wherever somebody opens Claude Code. The nearest lab can be in a repository of
/// somebody else, and a link in there must not take us to a file of whoever opened it.
fn of_the_lab(lab: &Lab, folder: &str, name: &str) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(lab.root())?;
    let inside = Folder::open(lab.root())?.enter_or_make(folder, 0o700)?;
    let path = lab.root().join(folder).join(name);
    let good = matches!(inside.kind(name)?, None | Some(Kind::File));
    anyhow::ensure!(good, "{} is not a file", path.display());
    Ok(path)
}

async fn run(arguments: Arguments) -> anyhow::Result<ExitCode> {
    let lab = || Lab::find(arguments.lab.as_deref());
    match arguments.command {
        Command::Run { events, run_id, hooks, no_telemetry, forward, every, limit, command } => {
            let lab = lab()?;
            let run_id = run_id.map_or_else(RunId::fresh, RunId::new);
            let events = events.unwrap_or_else(|| lab.run(&run_id).join("events.jsonl"));
            let recorder = Arc::new(Recorder::open(&events, Some(run_id), cc_host::host_id())?);
            let (program, rest) = command.split_first().context("which command?")?;
            let mut what = Launch::new(program, rest);
            what.stream = is_stream(rest);
            what.telemetry = !no_telemetry;
            what.forward = forward;
            what.key = Some(lab.private().join("seal.key"));
            what.look_at_program = (every > 0).then(|| Duration::from_millis(every));
            what.look_at_machine = what.look_at_program.map(|every| every * 4);
            what.limit = limit.map(Duration::from_secs);
            if hooks {
                anyhow::ensure!(
                    !rest.iter().any(|one| one.to_string_lossy().starts_with("--settings")),
                    "the command has --settings already. `cc-profiler hooks` prints what to put in there"
                );
                let settings = setup::hooks(&std::env::current_exe()?, None).to_string();
                what.arguments.splice(0..0, ["--settings".into(), settings.into()]);
            }
            // Then it has its task from the beginning.
            what.has_task = rest.iter().any(|one| one == "-p" || one == "--print");
            let started = SystemClock.now();
            let boot = cc_host::boot_id();
            let begins = RunStarted { experiment: None, arm: None, task: None, block: None, boot };
            recorder.record(Event::new(started, Source::Harness, Body::RunStarted(begins)))?;
            let finished = launch(what, recorder.clone(), told_to_stop(false)?).await?;
            eprintln!("cc-profiler: {} events in {}", recorder.written(), events.display());
            Ok(ExitCode::from(u8::try_from(finished.code()).unwrap_or(1)))
        }
        Command::Serve { listen, forward, events } => {
            let events = match events {
                Some(events) => events,
                None => lab()?.data().join("telemetry.jsonl"),
            };
            let recorder = Arc::new(Recorder::open(&events, None, cc_host::host_id())?);
            let mut interrupted = signal(SignalKind::interrupt())?;
            let mut ended = signal(SignalKind::terminate())?;
            let receiver = Receiver::start(recorder.clone(), &otlp::Options { listen, forward }).await?;
            println!("{}", receiver.url());
            eprintln!("cc-profiler: it goes to {}", events.display());
            let by_hand = tokio::select! {
                _ = interrupted.recv() => true,
                _ = ended.recv() => false,
            };
            let received = receiver.stop(Duration::from_secs(5)).await;
            eprintln!(
                "cc-profiler: {} requests, {} refused, {} events, {} not sent on",
                received.taken,
                received.refused,
                recorder.written(),
                received.dropped
            );
            Ok(ExitCode::from(if by_hand { 130 } else { 0 }))
        }
        // `main` has done it.
        Command::Hook { .. } => Ok(ExitCode::SUCCESS),
        Command::Hooks { events } => {
            let events = events.map(std::path::absolute).transpose()?;
            println!("{:#}", setup::hooks(&std::env::current_exe()?, events.as_deref()));
            Ok(ExitCode::SUCCESS)
        }
        Command::Env { endpoint, check: false, json, .. } => {
            let all = setup::telemetry(&endpoint);
            if json {
                println!("{}", serde_json::to_string(&all.into_iter().collect::<std::collections::BTreeMap<_, _>>())?);
            } else {
                for (name, value) in all {
                    println!("export {name}='{}'", value.replace('\'', r"'\''"));
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Env { check: true, claude, json, .. } => check(&claude, json),
        Command::Parse { file } => {
            let sealer = lab()?.sealer()?;
            let from: Box<dyn BufRead> = if file == Path::new("-") {
                Box::new(BufReader::new(std::io::stdin()))
            } else {
                Box::new(BufReader::new(std::fs::File::open(&file).with_context(|| file.display().to_string())?))
            };
            parse(from, sealer)
        }
        Command::Sample { pid, every, count } => {
            let mut machine = Sampler::new(".");
            let mut program = pid.map(|pid| TreeSampler::new("program", pid));
            let host = cc_host::host_id();
            let mut stop = std::pin::pin!(told_to_stop(true)?);
            for number in 0..count.unwrap_or(u64::MAX) {
                if number > 0 {
                    tokio::select! {
                        () = &mut stop => return Ok(ExitCode::from(130)),
                        () = tokio::time::sleep(Duration::from_millis(every.max(10))) => {}
                    }
                }
                let say = |body: Body| {
                    let mut event = Event::new(SystemClock.now(), Source::Host, body);
                    event.host_id.clone_from(&host);
                    print(&event)
                };
                say(Body::HostSample(machine.sample()))?;
                if let Some(program) = &mut program {
                    say(Body::ProcessSample(program.sample()))?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Probe { what } => {
            let folder = Scratch::new()?;
            match what {
                Probe::Overhead { rounds, limit, command } => {
                    for measure in overhead::measure(&command, rounds, &folder.0, Duration::from_secs(limit)).await? {
                        measure.print()?;
                    }
                }
                Probe::Hook { rounds } => overhead::hook(&std::env::current_exe()?, rounds, &folder.0)?.print()?,
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// A folder that goes when this does.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> anyhow::Result<Self> {
        let folder = std::env::temp_dir().join(format!("cc-profiler-{}", RunId::fresh()));
        std::fs::create_dir(&folder).with_context(|| folder.display().to_string())?;
        Ok(Self(folder))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Ends when somebody tells us to end. Ctrl-C in a terminal goes to the command as well as to us, and it is the command who
/// decides what to do with it: only if there is no terminal, or if `always`, it is for us.
fn told_to_stop(always: bool) -> std::io::Result<impl Future<Output = ()>> {
    let mut interrupted = signal(SignalKind::interrupt())?;
    let mut ended = signal(SignalKind::terminate())?;
    let mut hung_up = signal(SignalKind::hangup())?;
    let ours = always || !std::io::stdin().is_terminal();
    Ok(async move {
        loop {
            tokio::select! {
                _ = interrupted.recv() => if ours { return },
                _ = ended.recv() => return,
                _ = hung_up.recv() => return,
            }
        }
    })
}

fn check(claude: &OsStr, json: bool) -> anyhow::Result<ExitCode> {
    let check = setup::check(claude)?;
    if json {
        println!("{}", serde_json::to_string(&check)?);
    } else {
        println!("{} ({})", check.version, check.program.display());
        for name in &check.missing {
            println!("it does not know {name}");
        }
        if check.good() {
            println!("it knows everything that we use");
        }
    }
    Ok(ExitCode::from(u8::from(!check.good())))
}

fn print(event: &Event) -> anyhow::Result<()> {
    let mut line = serde_json::to_vec(event)?;
    line.push(b'\n');
    std::io::stdout().lock().write_all(&line)?;
    Ok(())
}

fn parse(from: Box<dyn BufRead>, sealer: Sealer) -> anyhow::Result<ExitCode> {
    let mut parser = Stream::new(Time::Saved, Some(sealer));
    let heard = SystemClock.now();
    for line in from.split(b'\n') {
        parser.line(&line?, heard).iter().try_for_each(print)?;
    }
    parser.finish().iter().try_for_each(print)?;
    let seen = parser.seen();
    eprintln!("cc-profiler: {} lines, {} that are not JSON", seen.lines, seen.broken);
    for (kind, count) in &seen.unknown {
        eprintln!("cc-profiler: {count} of a kind that it does not know: {kind}");
    }
    Ok(ExitCode::from(u8::from(seen.lines == 0)))
}
