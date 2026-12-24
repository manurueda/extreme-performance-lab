//! `cc-cache`: results of commands, by the content of everything that they depend on.

use anyhow::{Context, Result, bail};
use cc_cache::gc::Room;
use cc_cache::process::Watch;
use cc_cache::{Ask, Cache, How, State, probe};
use clap::{Args, Parser, Subcommand};
use lab_core::lab::Lab;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

/// Results of commands, by the content of everything that they depend on.
#[derive(Debug, Parser)]
#[command(version)]
struct Cli {
    /// Where the lab is
    #[arg(long, global = true, value_name = "FOLDER")]
    lab: Option<PathBuf>,
    /// Where the results are. By default, data/cache in the lab
    #[arg(long, global = true, value_name = "FOLDER", env = "CC_CACHE_DIR")]
    cache: Option<PathBuf>,
    /// Answer in JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    what: What,
}

#[derive(Debug, Subcommand)]
enum What {
    /// Run a command, or give what it made the last time that everything was like now
    Run {
        #[command(flatten)]
        ask: AskArgs,
        /// Keep a result that is a failure too
        #[arg(long)]
        keep_failures: bool,
        /// One of every N hits runs again, to compare. 0 is never
        #[arg(long, value_name = "N", default_value_t = 50)]
        check_every: u32,
        /// What it prints can be different each time: compare only files and exit code
        #[arg(long)]
        any_text: bool,
        /// How long the command may take
        #[arg(long, value_name = "SECONDS")]
        timeout: Option<f64>,
    },
    /// Say whether it would run, and what changed since the last time
    Explain {
        #[command(flatten)]
        ask: AskArgs,
    },
    /// What the cache has done, and how large it is
    Stats,
    /// Make room
    Gc {
        /// How large it may be, such as 500M or 10G
        #[arg(long, value_name = "SIZE", value_parser = size, default_value = "10G")]
        max_size: u64,
        /// How many days after its last use a result may stay
        #[arg(long, value_name = "DAYS", default_value_t = 30)]
        max_age: u32,
        /// Only say what would go
        #[arg(long)]
        dry_run: bool,
    },
    /// Use a key again that was turned off
    On {
        /// The key, as `explain` says it
        key: String,
    },
    /// Measure how long a hit and a miss take
    Probe {
        /// How many times
        #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..=10_000))]
        samples: u32,
        /// How many files the command reads
        #[arg(long, default_value_t = 200, value_parser = clap::value_parser!(u32).range(0..=100_000))]
        files: u32,
        /// How large its output is
        #[arg(long, value_parser = size, default_value = "1M")]
        bytes: u64,
    },
}

#[derive(Debug, Args)]
struct AskArgs {
    /// Files that it reads: a file, a folder, `src/**/*.rs`, or `!src/old/**` to leave some out
    #[arg(long = "input", value_name = "GLOB")]
    inputs: Vec<String>,
    /// A file or a folder that it makes
    #[arg(long = "output", value_name = "PATH")]
    outputs: Vec<String>,
    /// A program that takes part. Its file and its version are in the key
    #[arg(long = "tool", value_name = "NAME")]
    tools: Vec<String>,
    /// A variable that it gets. What nobody names, it does not get
    #[arg(long = "env", value_name = "NAME")]
    env: Vec<String>,
    /// The content of the inputs is enough, whatever the commit is
    #[arg(long)]
    any_commit: bool,
    /// What it makes does not have the path of this folder inside, so other worktrees can use it
    #[arg(long)]
    any_folder: bool,
    /// The program and its arguments
    #[arg(last = true, required = true, value_name = "COMMAND")]
    command: Vec<String>,
}

impl AskArgs {
    fn ask(self) -> Result<Ask> {
        Ok(Ask {
            folder: std::env::current_dir().context("this folder is not there any more")?,
            command: self.command,
            inputs: self.inputs,
            outputs: self.outputs,
            tools: self.tools,
            env: self.env,
            any_commit: self.any_commit,
            any_folder: self.any_folder,
        })
    }
}

/// `500M` in bytes.
fn size(text: &str) -> Result<u64, String> {
    let (number, times) = match text.char_indices().last() {
        Some((at, 'K' | 'k')) => (&text[..at], 1_u64 << 10),
        Some((at, 'M' | 'm')) => (&text[..at], 1 << 20),
        Some((at, 'G' | 'g')) => (&text[..at], 1 << 30),
        _ => (text, 1),
    };
    let number: u64 = number.parse().map_err(|_| "a size is a number with K, M or G behind".to_owned())?;
    number.checked_mul(times).ok_or_else(|| "it is too large".to_owned())
}

fn main() -> ExitCode {
    match go(Cli::parse()) {
        Ok(code) => code,
        Err(why) => {
            eprintln!("cc-cache: {why:#}");
            ExitCode::from(2)
        }
    }
}

fn say(value: &impl serde::Serialize) -> Result<()> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    Ok(std::io::stdout().lock().write_all(&line)?)
}

fn go(cli: Cli) -> Result<ExitCode> {
    let at = match cli.cache {
        Some(at) => at,
        None => Lab::find(cli.lab.as_deref())?.data().join("cache"),
    };
    let cache = Cache::open(at)?;
    match cli.what {
        What::Run { ask, keep_failures, check_every, any_text, timeout } => {
            let time = match timeout {
                Some(time) if !(time.is_finite() && time > 0.0 && time < 1e9) => {
                    bail!("--timeout is a number of seconds")
                }
                time => time.map(Duration::from_secs_f64),
            };
            let how = How { keep_failures, check_every, any_text, time };
            let ask = ask.ask()?;
            if cli.json {
                let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
                let answer = cache.run(&ask, how, &mut Watch { stdout: &mut stdout, stderr: &mut stderr })?;
                let mut value = serde_json::to_value(&answer)?;
                value["stdout"] = String::from_utf8_lossy(&stdout).into();
                value["stderr"] = String::from_utf8_lossy(&stderr).into();
                say(&value)?;
                return Ok(code(answer.code));
            }
            let mut watch = Watch { stdout: &mut std::io::stdout(), stderr: &mut std::io::stderr() };
            let answer = cache.run(&ask, how, &mut watch)?;
            let word = answer.state.word();
            let time = if answer.state == State::Hit {
                format!("{:.0} ms, and the command took {:.0} ms", answer.took_ms, answer.command_ms)
            } else {
                format!("{:.0} ms", answer.took_ms)
            };
            eprintln!("cc-cache: {word} in {time}");
            const MOST: usize = 10;
            for note in answer.notes.iter().take(MOST) {
                eprintln!("cc-cache: {note}");
            }
            if answer.notes.len() > MOST {
                eprintln!("cc-cache: and {} more", answer.notes.len() - MOST);
            }
            Ok(code(answer.code))
        }
        What::Explain { ask } => {
            let explanation = cache.explain(&ask.ask()?)?;
            if cli.json {
                say(&explanation)?;
            } else {
                println!("{} {}", explanation.state.word(), explanation.key);
                for why in &explanation.why {
                    println!("  {why}");
                }
            }
            Ok(if explanation.state == State::Hit { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
        What::Stats => {
            let stats = cache.stats()?;
            if cli.json {
                say(&stats)?;
                return Ok(ExitCode::SUCCESS);
            }
            println!("hits          {}", stats.hits);
            println!("misses        {}", stats.misses);
            println!("checked again {} the same, {} not", stats.checked, stats.differed);
            println!("saved         ~{:.1} s", stats.saved_ms / 1000.0);
            println!("results       {}, {:.1} MiB", stats.entries, stats.bytes as f64 / f64::from(1 << 20));
            println!("keys off      {}", stats.keys_off);
            for (why, times) in &stats.not_kept {
                println!("not kept      {times}: {why}");
            }
            Ok(ExitCode::SUCCESS)
        }
        What::Gc { max_size, max_age, dry_run } => {
            let age = Duration::from_secs(u64::from(max_age) * 24 * 3600);
            let went = cache.clean(Room { bytes: Some(max_size), age: Some(age), only_say: dry_run })?;
            if cli.json {
                say(&went)?;
            } else {
                let word = if dry_run { "would go" } else { "went" };
                println!("{} results and {} contents {word}: {} bytes", went.entries, went.blobs, went.bytes);
                println!("{} bytes stay", went.left);
                if went.in_use > 0 {
                    println!("{} more are in use", went.in_use);
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        What::On { key } => {
            let was_off = cache.turn_on(&key)?;
            println!("{}", if was_off { "it is used again" } else { "it was not off" });
            Ok(if was_off { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
        What::Probe { samples, files, bytes } => {
            for measure in probe::probe(&cache, probe::Size { samples, files, bytes })? {
                measure.print()?;
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// The exit code of the command, as it was.
fn code(of: i32) -> ExitCode {
    ExitCode::from(u8::try_from(of).unwrap_or(1))
}
