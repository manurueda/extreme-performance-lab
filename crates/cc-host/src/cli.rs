//! The commands of `cc-host`.

use crate::{Sampler, TreeSampler, environment, guard, host_id};
use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use lab_core::event::{Body, Event, Source};
use lab_core::jsonl::Writer;
use lab_core::lab::Lab;
use lab_core::{Clock, RunId, SystemClock, measure};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// The machine: how it is, what it is, and what it can do.
#[derive(Debug, Parser)]
#[command(name = "cc-host", version)]
struct Cli {
    /// The folder of the lab. Without it, the nearest one above with a `lab.toml`.
    #[arg(long, global = true, env = lab_core::lab::VARIABLE, value_name = "FOLDER")]
    lab: Option<PathBuf>,
    /// Answer in JSON, one object for each line.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Action,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// How the machine is now.
    Sample {
        /// For how long to look, in milliseconds, to say how busy it is.
        #[arg(long, default_value_t = 500, value_parser = clap::value_parser!(u64).range(10..=60_000))]
        over_ms: u64,
    },
    /// How the machine is, and the programs that you say, again and again, as events of the lab.
    Watch(Watch),
    /// Where a run would happen, to know which ones can be compared.
    Environment {
        /// The tools whose version matters.
        #[arg(long, value_delimiter = ',', default_value = "rustc,cargo,git,node")]
        tools: Vec<String>,
    },
    /// What this machine is: hardware, system, shell, toolchains, disks, network, and what else runs. It only looks.
    Inventory {
        /// Keep it in `private/` of the lab too, only for you.
        #[arg(long)]
        save: bool,
    },
    /// Questions that take a while. The answer is a measure for each thing, in JSON.
    #[command(subcommand)]
    Probe(crate::probe::Probe),
}

#[derive(Debug, Args)]
struct Watch {
    /// How often to look, in milliseconds.
    #[arg(long, default_value_t = 1000, value_parser = clap::value_parser!(u64).range(10..=3_600_000))]
    every_ms: u64,
    /// How many times to look. Without it, until somebody ends it or every program that it watches has ended.
    #[arg(long)]
    count: Option<u64>,
    /// A program to follow, with all that it starts: its name for us and its number.
    #[arg(long = "pid", value_name = "NAME=PID", value_parser = named)]
    pids: Vec<(String, u32)>,
    /// Add the events to this file, and not to the standard output.
    #[arg(long, value_name = "FILE")]
    out: Option<PathBuf>,
    /// The run that they are of.
    #[arg(long, value_name = "RUN")]
    run: Option<String>,
}

fn named(text: &str) -> Result<(String, u32), String> {
    let (name, pid) = text.split_once('=').ok_or("it is a name, an equals sign and a number")?;
    Ok((name.to_owned(), pid.parse().map_err(|_| format!("`{pid}` is not the number of a process"))?))
}

/// Does what the arguments say. 0: done. 1: done, and the answer is no. 2: it could not.
pub fn main() -> ExitCode {
    let cli = Cli::parse();
    let done = guard::install().context("the signals").and_then(|()| run(cli));
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        // Whoever was reading has enough.
        Err(problem) if closed(&problem) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("cc-host: {problem:#}");
            ExitCode::from(2)
        }
    }
}

fn closed(problem: &anyhow::Error) -> bool {
    let of = |cause: &(dyn std::error::Error + 'static)| {
        cause.downcast_ref::<io::Error>().is_some_and(|problem| problem.kind() == io::ErrorKind::BrokenPipe)
    };
    problem.chain().any(of)
}

fn run(cli: Cli) -> Result<bool> {
    let lab = Lab::find(cli.lab.as_deref())?;
    match cli.command {
        Action::Sample { over_ms } => {
            let mut sampler = Sampler::new(lab.root());
            std::thread::sleep(Duration::from_millis(over_ms));
            show(&sampler.sample(), cli.json)?;
        }
        Action::Watch(options) => watch(&lab, &options)?,
        Action::Environment { tools } => {
            let tools: Vec<&str> = tools.iter().map(String::as_str).collect();
            show(&environment(&lab, &tools), cli.json)?;
        }
        Action::Inventory { save } => {
            let inventory = crate::inventory::take(&lab)?;
            show(&inventory, cli.json)?;
            if save {
                let host = host_id().map_or_else(|| "host".to_owned(), |host| host.to_string());
                let path = lab.private().join(format!("inventory-{host}.json"));
                lab_core::jsonl::replace(&path, &serde_json::to_vec_pretty(&inventory)?)?;
                eprintln!("kept in {}", path.display());
            }
        }
        Action::Probe(probe) => return probe.run(&lab),
    }
    Ok(true)
}

/// One object: a line of JSON, or a name and a value on each line.
fn show(value: &impl serde::Serialize, json: bool) -> Result<()> {
    let mut out = io::stdout().lock();
    if json {
        serde_json::to_writer(&mut out, value)?;
        writeln!(out)?;
    } else {
        lines(&mut out, "", &serde_json::to_value(value)?)?;
    }
    out.flush()?;
    Ok(())
}

fn lines(out: &mut impl Write, name: &str, value: &serde_json::Value) -> io::Result<()> {
    let inside = |field: &str| if name.is_empty() { field.to_owned() } else { format!("{name}.{field}") };
    match value {
        serde_json::Value::Object(fields) => {
            fields.iter().try_for_each(|(field, value)| lines(out, &inside(field), value))
        }
        serde_json::Value::Array(all) => {
            all.iter().enumerate().try_for_each(|(at, value)| lines(out, &inside(&at.to_string()), value))
        }
        serde_json::Value::Null => writeln!(out, "{name:<28} unknown"),
        serde_json::Value::String(text) => writeln!(out, "{name:<28} {text}"),
        serde_json::Value::Number(value) => writeln!(out, "{name:<28} {}", number(name, value)),
        other => writeln!(out, "{name:<28} {other}"),
    }
}

/// A number as people read it, for the name that it has. With `--json` it is as it was measured.
fn number(name: &str, value: &serde_json::Number) -> String {
    let field = name.rsplit('.').next().unwrap_or(name);
    match value.as_f64() {
        Some(size) if field.ends_with("bytes") => measure::bytes(size),
        Some(share) if ["cpu", "cpu_performance", "cpu_efficiency", "gpu"].contains(&field) => {
            format!("{}%", measure::digits(share * 100.0))
        }
        Some(other) if value.is_f64() => measure::digits(other),
        _ => value.to_string(),
    }
}

fn watch(lab: &Lab, options: &Watch) -> Result<()> {
    let mut file = options.out.as_ref().map(Writer::open).transpose()?;
    let host = host_id();
    let run = options.run.as_ref().map(RunId::new);
    let mut sampler = Sampler::new(lab.root());
    let mut trees: Vec<_> = options.pids.iter().map(|(name, pid)| TreeSampler::new(name, *pid)).collect();
    let every = Duration::from_millis(options.every_ms);
    let mut next = Instant::now() + every;
    for _ in 0..options.count.unwrap_or(u64::MAX) {
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
        // If one look took too long, the next ones do not hurry to make up for it.
        next = (next + every).max(Instant::now());
        let mut bodies = vec![Body::HostSample(sampler.sample())];
        let samples: Vec<_> = trees.iter_mut().map(TreeSampler::sample).collect();
        let over = !samples.is_empty() && samples.iter().all(|sample| sample.processes == 0);
        bodies.extend(samples.into_iter().map(Body::ProcessSample));
        for body in bodies {
            let mut event = Event::new(SystemClock.now(), Source::Host, body);
            event.host_id.clone_from(&host);
            event.run_id.clone_from(&run);
            match &mut file {
                Some(file) => file.write(&event)?,
                None => show(&event, true)?,
            }
        }
        if over {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_for_people_and_json_is_for_programs() {
        let sample = serde_json::json!({
            "cpu": 0.12345, "disk_free_bytes": 80_647_499_776_u64, "load_1m": 3.808_105_468_75, "power_w": null,
            "disks": [{ "bytes": 1536 }], "cores": 8, "cpu_name": "M9",
        });
        let mut text = Vec::new();
        lines(&mut text, "", &sample).unwrap();
        let text = String::from_utf8(text).unwrap();
        let words: Vec<String> =
            text.lines().map(|line| line.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
        for line in [
            "cpu 12.3%",
            "disk_free_bytes 75.1 GiB",
            "load_1m 3.81",
            "power_w unknown",
            "disks.0.bytes 1.5 KiB",
            "cores 8",
            "cpu_name M9",
        ] {
            assert!(words.iter().any(|one| one == line), "{line}: {text}");
        }
    }
}
