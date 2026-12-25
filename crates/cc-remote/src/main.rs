//! `cc-remote`: runs tools on other machines, and says when it is worth it.

use anyhow::{Context, Result, bail};
use cc_remote::check::{About, Fit, fit, here, there};
use cc_remote::compare::{Comparison, Verdict, compare};
use cc_remote::spread::{self, BuildOptions, CratesOptions, Report, Runner, Select, TestOptions, Who};
use cc_remote::{Host, Hosts, Job, Ssh, probe};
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
    /// Share the tests, the programs or the libraries of a Cargo workspace among several machines
    Spread {
        #[command(subcommand)]
        what: Spread,
    },
    /// Measure how far away a machine is, or with `spread`, what sharing with several gives
    #[command(args_conflicts_with_subcommands = true)]
    Probe {
        #[command(subcommand)]
        what: Option<ProbeWhat>,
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

#[derive(Debug, Subcommand)]
enum Spread {
    /// Build the tests once, here, and run them in parts. It ends with 1 if some test fails
    Tests {
        #[command(flatten)]
        machines: Machines,
        #[command(flatten)]
        tests: HowTests,
        /// Run them on this machine alone too, and say what was saved
        #[arg(long)]
        compare: bool,
        #[command(flatten)]
        select: Select,
    },
    /// Make whole programs, each one on one machine, and bring them back checked. It ends with 1 if some do not compile
    Build {
        #[command(flatten)]
        machines: Machines,
        /// Make the test programs too
        #[arg(long)]
        tests: bool,
        /// Where the programs go. By default `spread/` in the target folder
        #[arg(long, value_name = "FOLDER")]
        to: Option<PathBuf>,
        /// Begin from nothing on every machine, and leave nothing for the next time
        #[arg(long)]
        cold: bool,
        /// Make them on this machine alone too, all of it from nothing, and say what was saved
        #[arg(long)]
        compare: bool,
        #[command(flatten)]
        select: Select,
    },
    /// Build here as always, while the others make the code of some libraries. It ends with 1 if it does not compile
    Crates {
        #[command(flatten)]
        machines: Machines,
        /// Make the test programs too
        #[arg(long)]
        tests: bool,
        /// How many compilers work here at once. One for each processor if nobody says
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=1024))]
        jobs: Option<u32>,
        /// Make everything here, from nothing, and compare all the code byte by byte with what the others make
        #[arg(long, conflicts_with = "no_here")]
        check: bool,
        /// Build on this machine alone too, both from nothing, and say what was saved. What it makes goes nowhere
        #[arg(long, conflicts_with = "check")]
        compare: bool,
        #[command(flatten)]
        select: Select,
    },
}

#[derive(Debug, Subcommand)]
enum ProbeWhat {
    /// Measure what sharing gives and what it costs, as `remote.spread`
    Spread {
        /// What to share
        #[arg(long, value_enum, default_value_t = Shared::Tests)]
        what: Shared,
        /// Who does it, to compare them as the arms of an experiment
        #[arg(long, value_enum, default_value_t = Who::Both)]
        who: Who,
        /// How many times
        #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u32).range(1..=1000))]
        samples: u32,
        #[command(flatten)]
        machines: Machines,
        #[command(flatten)]
        tests: HowTests,
        #[command(flatten)]
        select: Select,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum Shared {
    Tests,
    Build,
    Crates,
}

/// Who takes part, and what they get.
#[derive(Debug, clap::Args)]
struct Machines {
    /// One of the machines. All of hosts.toml if nobody says
    #[arg(long = "host", value_name = "NAME")]
    hosts: Vec<String>,
    /// This machine takes no part: it only builds the tests, or what the others cannot make
    #[arg(long)]
    no_here: bool,
    /// Files that do not leave this machine, besides those that Git ignores: a file, a folder, `docs/**`
    #[arg(long, value_name = "GLOB")]
    leave_out: Vec<String>,
    /// A variable of here that the others get
    #[arg(long = "env", value_name = "NAME")]
    env: Vec<String>,
    /// How long each part has
    #[arg(long, value_name = "SECONDS", default_value_t = 3600.0)]
    timeout: f64,
    /// Take machines too where `check` says that what is made on one only may run on the other
    #[arg(long)]
    perhaps: bool,
}

/// How tests run.
#[derive(Debug, clap::Args)]
struct HowTests {
    /// Who runs them
    #[arg(long, value_enum, default_value_t = Runner::Auto)]
    runner: Runner,
    /// With nextest, in how many parts. Three for each machine if nobody says
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=10_000))]
    parts: Option<u32>,
    /// A profile of nextest
    #[arg(long, value_name = "NAME")]
    nextest_profile: Option<String>,
    /// What fails on another machine runs again here, and then only that counts
    #[arg(long, conflicts_with = "no_here")]
    again_here: bool,
}

impl From<HowTests> for TestOptions {
    fn from(tests: HowTests) -> Self {
        let HowTests { runner, parts, nextest_profile, again_here } = tests;
        Self { runner, parts, nextest_profile, again_here }
    }
}

impl Machines {
    fn options(self, hosts: &Hosts, ssh: Ssh, select: Select, who: Who) -> Result<spread::Options> {
        let mut names = if self.hosts.is_empty() { chosen(hosts, None)? } else { self.hosts };
        names.sort_unstable();
        names.dedup();
        let named = |name: String| -> Result<(String, Host)> { Ok((name.clone(), hosts.get(&name)?.clone())) };
        Ok(spread::Options {
            ssh,
            hosts: names.into_iter().map(named).collect::<Result<_>>()?,
            here: !self.no_here,
            folder: std::env::current_dir().context("this folder is not there any more")?,
            select,
            leave_out: self.leave_out,
            env: self.env,
            time: seconds(self.timeout)?,
            perhaps: self.perhaps,
            who,
            here_first: false,
        })
    }
}

fn seconds(time: f64) -> Result<Duration> {
    if !(time.is_finite() && time > 0.0 && time <= 1e7) {
        bail!("--timeout is a number of seconds");
    }
    Ok(Duration::from_secs_f64(time))
}

fn main() -> ExitCode {
    if let Some(code) = spread::instead() {
        return code;
    }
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
    let ssh = Ssh { program: cli.ssh, ..Default::default() };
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
        What::Spread { what } => {
            let who = |compare| if compare { Who::Both } else { Who::Spread };
            let report = match what {
                Spread::Tests { machines, tests, compare, select } => {
                    spread::tests(&machines.options(&hosts, ssh, select, who(compare))?, &tests.into())?
                }
                Spread::Build { machines, tests, to, cold, compare, select } => {
                    let options = machines.options(&hosts, ssh, select, who(compare))?;
                    spread::build(&options, &BuildOptions { tests, to, cold })?
                }
                Spread::Crates { machines, tests, jobs, check, compare, select } => {
                    let options = machines.options(&hosts, ssh, select, who(compare))?;
                    spread::crates(&options, &CratesOptions { tests, jobs, check, cold: false })?
                }
            };
            if cli.json {
                say(&report)?;
            } else {
                show_spread(&report);
            }
            Ok(match (report.fine, report.problems.is_empty()) {
                (true, _) => ExitCode::SUCCESS,
                (_, true) => ExitCode::from(1),
                _ => ExitCode::from(2),
            })
        }
        What::Probe { what: Some(ProbeWhat::Spread { what, who, samples, machines, tests, select }), .. } => {
            let mut options = machines.options(&hosts, ssh, select, who)?;
            let tests = tests.into();
            // What a probe makes goes nowhere.
            let place = tempfile::tempdir()?;
            let programs = BuildOptions { to: Some(place.path().to_owned()), cold: true, ..Default::default() };
            let libraries = CratesOptions { cold: true, ..Default::default() };
            let (name, machines) = match what {
                Shared::Tests => ("tests", options.hosts.clone()),
                Shared::Build => ("build", options.hosts.clone()),
                Shared::Crates => ("crates", options.hosts.clone()),
            };
            let measure = spread::probe(name, who, &machines, samples, |sample| {
                // Who goes first changes, so that what changes slowly is not always of the same one.
                options.here_first = sample % 2 == 1;
                match what {
                    Shared::Tests => spread::tests(&options, &tests),
                    Shared::Build => spread::build(&options, &programs),
                    Shared::Crates => spread::crates(&options, &libraries),
                }
            });
            measure.print()?;
            Ok(ExitCode::SUCCESS)
        }
        What::Probe { host, samples, bytes, .. } => {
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
    let folder = std::env::current_dir().context("this folder is not there any more")?;
    Ok(Job { folder, command, inputs, outputs, env, time: seconds(time)? })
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
    show_worth(verdict);
}

fn show_worth(verdict: &Verdict) {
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

fn show_spread(report: &Report) {
    for note in &report.notes {
        eprintln!("cc-remote: {note}");
    }
    for (name, why) in &report.refused {
        eprintln!("cc-remote: {name} did not take part: {why}");
    }
    // Of hundreds of libraries, only those that are not as they should be.
    for part in report.parts.iter().filter(|part| report.what != "crates" || !part.done.fine) {
        let done = &part.done;
        let word = if done.fine { "ok" } else { "FAILED" };
        let tests = match (done.passed, done.failed) {
            (Some(passed), Some(failed)) => format!(": {passed} passed, {failed} failed"),
            _ => String::new(),
        };
        println!("{word:<7} {} on {}{tests}", part.name, part.machine);
        if let Some(artifact) = &done.artifact {
            println!("        {} ({} bytes, sha256 {})", artifact.path.display(), artifact.bytes, artifact.sha);
        }
        for name in &done.failures {
            println!("        {name}");
        }
        if let Some(said) = &done.said {
            println!("{said}");
        }
    }
    for problem in &report.problems {
        println!("PROBLEM {problem}");
    }
    for (name, share) in &report.machines {
        println!(
            "{name}: {} parts, {:.0} ms of work and {:.0} ms of way, {} bytes sent and {} back",
            share.parts, share.work_ms, share.way_ms, share.sent_bytes, share.received_bytes
        );
        if let Some(why) = &share.gone {
            println!("  it could not go on, and others did its part: {why}");
        }
    }
    if report.build_ms > 0.0 {
        println!("building      {:.0} ms, once and here", report.build_ms);
    }
    if let Some(wall) = report.wall_ms {
        println!("shared        {wall:.0} ms, of them {:.0} getting ready", report.prepare_ms);
    }
    match &report.here_ms {
        Observed::Known(here) => println!("here alone    {here:.0} ms"),
        Observed::Estimated { value, method } => println!("here alone    ~{value:.0} ms: {method}"),
        Observed::Unknown(why) => println!("here alone    unknown: {why}"),
    }
    if let (Some(here), Some(wall)) = (report.here_ms.value(), report.wall_ms) {
        let word = if *here > wall { "it saves     " } else { "it costs more" };
        println!("{word} {:.0} ms", (here - wall).abs());
    }
    if let Some(verdict) = &report.verdict {
        println!("the way       {:.0} ms without what was sent", verdict.fixed_ms);
        show_worth(verdict);
    }
}

#[cfg(test)]
mod checks {
    use super::*;

    #[test]
    fn the_arguments_do_not_contradict_each_other() {
        <Cli as clap::CommandFactory>::command().debug_assert();
    }
}
