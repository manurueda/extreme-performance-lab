//! `cc-remote`: runs tools on other machines, and says when it is worth it.

use anyhow::{Context, Result, bail};
use cc_remote::check::{About, Fit, fit, here, there};
use cc_remote::compare::{Comparison, compare};
use cc_remote::{Hosts, Job, Ssh, probe};
use clap::{Parser, Subcommand};
use lab_core::Observed;
use lab_core::lab::Lab;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

/// Runs tools on other machines, and says when it is worth it.
#[derive(Debug, Parser)]
#[command(version)]
struct Cli {
    /// Where the lab is. Its hosts.toml says which machines there are
    #[arg(long, global = true, value_name = "FOLDER")]
    lab: Option<PathBuf>,
    /// The program that takes us there
    #[arg(long, global = true, value_name = "PROGRAM", env = "CC_REMOTE_SSH", default_value = "ssh")]
    ssh: PathBuf,
    /// Answer in JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    what: What,
}

#[derive(Debug, Subcommand)]
enum What {
    /// What each machine is and has, and whether a program that is made there runs here
    Check {
        /// Only this one
        #[arg(long)]
        host: Option<String>,
        /// A program that it should have
        #[arg(long = "tool", value_name = "NAME")]
        tools: Vec<String>,
    },
    /// Run a command there with these files, and bring back what it makes
    Run {
        /// Where
        #[arg(long)]
        host: String,
        /// Files that it reads: a file, a folder, `src/**/*.rs`, or `!src/old/**` to leave some out
        #[arg(long = "input", value_name = "GLOB")]
        inputs: Vec<String>,
        /// A file or a folder that it makes
        #[arg(long = "output", value_name = "PATH")]
        outputs: Vec<String>,
        /// A variable of here that it gets
        #[arg(long = "env", value_name = "NAME")]
        env: Vec<String>,
        /// How long it has
        #[arg(long, value_name = "SECONDS", default_value_t = 3600.0)]
        timeout: f64,
        /// Run it here too, and say whether going there is worth it. What it makes goes nowhere
        #[arg(long)]
        compare: bool,
        /// How many times, to compare
        #[arg(long, default_value_t = 3, requires = "compare", value_parser = clap::value_parser!(u32).range(1..=1000))]
        samples: u32,
        /// The program and its arguments
        #[arg(last = true, required = true, value_name = "COMMAND")]
        command: Vec<String>,
    },
    /// Measure how far away a machine is
    Probe {
        /// Which one. All of them if nobody says
        #[arg(long)]
        host: Option<String>,
        /// How many times
        #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u32).range(1..=10_000))]
        samples: u32,
        /// How much to send each time
        #[arg(long, default_value_t = 4 << 20, value_parser = clap::value_parser!(u64).range(1..=1 << 30))]
        bytes: u64,
    },
}

fn main() -> ExitCode {
    match go(Cli::parse()) {
        Ok(code) => code,
        Err(why) => {
            eprintln!("cc-remote: {why:#}");
            ExitCode::from(2)
        }
    }
}

fn say(value: &impl serde::Serialize) -> Result<()> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    Ok(std::io::stdout().lock().write_all(&line)?)
}

/// The machines that somebody means.
fn chosen(hosts: &Hosts, one: Option<&String>) -> Result<Vec<String>> {
    if let Some(name) = one {
        hosts.get(name)?;
        return Ok(vec![name.clone()]);
    }
    if hosts.hosts.is_empty() {
        bail!("hosts.toml has no machine");
    }
    Ok(hosts.hosts.keys().cloned().collect())
}

fn go(cli: Cli) -> Result<ExitCode> {
    let hosts = Hosts::read(&Lab::find(cli.lab.as_deref())?)?;
    let ssh = Ssh { program: cli.ssh };
    match cli.what {
        What::Check { host, tools } => {
            let ours = here(&tools)?;
            let mut fine = true;
            for name in chosen(&hosts, host.as_ref())? {
                match there(&ssh, hosts.get(&name)?, &tools) {
                    Ok(about) => {
                        fine &= about.lacks.is_empty() && about.tools.values().all(Option::is_some);
                        let fit = fit(&about, &ours);
                        if cli.json {
                            let mut value = serde_json::to_value(&about)?;
                            value["host"] = name.into();
                            value["fit"] = serde_json::to_value(&fit)?;
                            say(&value)?;
                        } else {
                            show(&name, &about, &ours, &fit);
                        }
                    }
                    Err(why) => {
                        fine = false;
                        if cli.json {
                            say(&serde_json::json!({ "host": name, "error": format!("{why:#}") }))?;
                        } else {
                            println!("{name}: {why:#}");
                        }
                    }
                }
            }
            Ok(if fine { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
        What::Run { host, inputs, outputs, env, timeout, compare: true, samples, command } => {
            let job = job(command, inputs, outputs, env, timeout)?;
            let found = compare(&job, &ssh, hosts.get(&host)?, samples)?;
            if cli.json {
                say(&found)?;
            } else {
                show_comparison(&found);
            }
            Ok(if found.verdict.saved_ms > 0.0 { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
        What::Run { host, inputs, outputs, env, timeout, command, .. } => {
            let job = job(command, inputs, outputs, env, timeout)?;
            let mut printed = Vec::new();
            let mut out = std::io::stdout();
            let out: &mut dyn Write = if cli.json { &mut printed } else { &mut out };
            let answer = job.run(&ssh, hosts.get(&host)?, out)?;
            for note in &answer.notes {
                eprintln!("cc-remote: {note}");
            }
            if cli.json {
                let mut value = serde_json::to_value(&answer)?;
                value["stdout"] = String::from_utf8_lossy(&printed).into();
                say(&value)?;
            } else {
                let times = &answer.times;
                eprintln!(
                    "cc-remote: {:.0} ms on {host}: {:.0} connecting, {:.0} preparing ({} bytes sent), {:.0} the \
                     command, {:.0} bringing back",
                    times.total_ms,
                    times.connect_ms,
                    times.prepare_ms,
                    times.sent_bytes,
                    times.command_ms,
                    times.receive_ms
                );
            }
            if answer.late {
                eprintln!("cc-remote: its time was over");
            }
            if !answer.missing.is_empty() {
                eprintln!("cc-remote: it did not make {}", answer.missing.join(", "));
                if answer.code == 0 {
                    return Ok(ExitCode::from(2));
                }
            }
            Ok(ExitCode::from(u8::try_from(answer.code).unwrap_or(1)))
        }
        What::Probe { host, samples, bytes } => {
            for name in chosen(&hosts, host.as_ref())? {
                for measure in probe::probe(&ssh, &name, hosts.get(&name)?, samples, bytes)? {
                    measure.print()?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn job(command: Vec<String>, inputs: Vec<String>, outputs: Vec<String>, env: Vec<String>, time: f64) -> Result<Job> {
    if !(time.is_finite() && time > 0.0 && time <= 1e7) {
        bail!("--timeout is a number of seconds");
    }
    let folder = std::env::current_dir().context("this folder is not there any more")?;
    Ok(Job { folder, command, inputs, outputs, env, time: Duration::from_secs_f64(time) })
}

fn show(name: &str, about: &About, ours: &About, fit: &Fit) {
    let word = |text: &Option<String>| text.clone().unwrap_or_else(|| "unknown".to_owned());
    println!("{name}: {} {} on {}", about.system, word(&about.version), about.machine);
    if let Some(libc) = &about.libc {
        println!("  {libc}");
    }
    if let Some(cores) = about.cores {
        println!("  {cores} processors");
    }
    if let Some(free) = about.free_bytes {
        println!("  {:.1} GiB free", free as f64 / f64::from(1 << 30));
    }
    match fit {
        Fit::Yes => println!("  a program that is made there runs here"),
        Fit::Perhaps(why) => println!("  a program that is made there may run here: {why}"),
        Fit::No(why) => println!("  a program that is made there does not run here: {why}"),
    }
    for lack in &about.lacks {
        println!("  it has no {lack}, and without it nothing can run there");
    }
    for (tool, says) in &about.tools {
        match (says, ours.tools.get(tool).and_then(Option::as_ref)) {
            (None, _) => println!("  {tool}: it is not there"),
            (Some(says), Some(here)) if says == here => println!("  {tool}: {says}, as here"),
            (Some(says), Some(here)) => println!("  {tool}: {says}, and here {here}"),
            (Some(says), None) => println!("  {tool}: {says}, and here there is none"),
        }
    }
}

fn show_comparison(found: &Comparison) {
    let list = |all: Vec<f64>| all.iter().map(|time| format!("{time:.0}")).collect::<Vec<_>>().join(", ");
    println!("here          {} ms", list(found.here_ms.clone()));
    println!("there         {} ms, with the way", list(found.there.iter().map(|times| times.total_ms).collect()));
    println!("  the command {} ms", list(found.there.iter().map(|times| times.command_ms).collect()));
    println!("  sent        {} bytes", list(found.there.iter().map(|times| times.sent_bytes as f64).collect()));
    let verdict = &found.verdict;
    println!("the way       {:.0} ms with nothing to send", verdict.fixed_ms);
    if verdict.saved_ms > 0.0 {
        println!("it saves      {:.0} ms", verdict.saved_ms);
    } else {
        println!("it costs      {:.0} ms more", -verdict.saved_ms);
    }
    let estimate = |what: &str, value: &Observed<f64>, unit: &str| match value {
        Observed::Known(value) => println!("{what} {value:.0} {unit}"),
        Observed::Estimated { value, method } => println!("{what} ~{value:.0} {unit}, if {method}"),
        Observed::Unknown(why) => println!("{what} unknown: {why}"),
    };
    estimate("worth it from", &verdict.worth_from_ms, "ms here");
    match &verdict.worth_up_to_bytes {
        Observed::Estimated { value, method } => println!("worth sending up to ~{value:.0} bytes: {method}"),
        other => estimate("worth sending up to", other, "bytes"),
    }
}
