//! A command with a profiler of the system next to it, for when the numbers say that something is slow and not why.

use super::{plist, state};
use crate::child::{self, Background};
use crate::environment::find_program;
use anyhow::{Context, Result, bail};
use clap::{Args, ValueEnum};
use lab_core::RunId;
use lab_core::lab::Lab;
use lab_core::measure::{Measure, Unit};
use lab_core::private::scrub;
use std::ffi::OsString;
use std::io;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// How to ask it.
#[derive(Debug, Args)]
pub struct Options {
    /// Which profiler. Without it, the first one that is installed.
    #[arg(long, value_enum)]
    with: Option<Profiler>,
    /// For how long, in seconds, before everything is ended.
    #[arg(long, default_value_t = 600, value_parser = clap::value_parser!(u64).range(1..=86_400))]
    seconds: u64,
    /// The folder for what it finds. Without it, a new one in `data/profiles` of the lab.
    #[arg(long, value_name = "FOLDER")]
    out: Option<PathBuf>,
    /// The command, after `--`.
    #[arg(last = true, required = true)]
    command: Vec<OsString>,
}

/// A profiler that somebody can have installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Profiler {
    /// <https://github.com/mstange/samply>, with a view for a browser.
    Samply,
    /// What every Mac has. It sees only the first process of the command.
    Sample,
    /// The one of Xcode, for Instruments.
    Xctrace,
    /// The one of the kernel of Linux.
    Perf,
}

impl Profiler {
    /// In the order in which we look for them.
    const HERE: &[Self] = if cfg!(target_os = "macos") {
        &[Self::Samply, Self::Sample, Self::Xctrace]
    } else {
        &[Self::Samply, Self::Perf]
    };

    fn name(self) -> &'static str {
        match self {
            Self::Samply => "samply",
            Self::Sample => "sample",
            Self::Xctrace => "xctrace",
            Self::Perf => "perf",
        }
    }

    fn profile(self) -> &'static str {
        match self {
            Self::Samply => "samply.json.gz",
            Self::Sample => "sample.txt",
            Self::Xctrace => "time.trace",
            Self::Perf => "perf.data",
        }
    }

    /// The command with the profiler around it.
    fn around(self, program: &Path, to: &Path, command: &[OsString]) -> Command {
        if self == Self::Sample {
            let mut plain = Command::new(&command[0]);
            plain.args(&command[1..]);
            return plain;
        }
        let mut whole = Command::new(program);
        match self {
            Self::Samply => whole.args(["record", "--save-only", "-o"]).arg(to).arg("--"),
            Self::Xctrace => {
                whole.args(["record", "--no-prompt", "--template", "Time Profiler", "--output"]).arg(to);
                whole.args(["--target-stdout", "-", "--launch", "--"])
            }
            _ => whole.args(["record", "-g", "-o"]).arg(to).arg("--"),
        };
        whole.args(command);
        whole
    }
}

pub(super) fn run(options: Options, lab: &Lab) -> Result<bool> {
    let wanted = options.with.as_ref().map_or(Profiler::HERE, std::slice::from_ref);
    let found = wanted.iter().find_map(|one| Some((*one, find_program(one.name())?)));
    let Some((profiler, program)) = found else {
        let names: Vec<_> = wanted.iter().map(|one| one.name()).collect();
        bail!("not installed: {}", names.join(", "));
    };
    let folder = options.out.unwrap_or_else(|| lab.data().join("profiles").join(RunId::fresh().as_str()));
    std::fs::create_dir_all(&folder).with_context(|| format!("{}", folder.display()))?;
    let held = std::fs::File::open(&folder).inspect(|folder| lab_core::kept::hold(folder));
    let profile = folder.join(profiler.profile());

    let mut measure = state(Measure::new("host.deep")).label("with", profiler.name());
    let powers = folder.join("powermetrics.plist");
    let power = powermetrics(&powers, &mut measure);
    let mut asked = options.command;
    // This one does not look in the PATH.
    if profiler == Profiler::Xctrace
        && let Some(whole) = find_program(&asked[0].to_string_lossy())
    {
        asked[0] = std::path::absolute(&whole).unwrap_or(whole).into();
    }
    let mut command = profiler.around(&program, &profile, &asked);
    // Our answer is on the standard output, so what the command says goes to whoever watches.
    command.stdin(Stdio::null()).stdout(io::stderr().as_fd().try_clone_to_owned()?);
    let limit = Duration::from_secs(options.seconds);
    let mut watcher = None;
    let finished = child::measure_with(command, Some(limit), |pid| {
        if profiler == Profiler::Sample {
            let mut sample = Command::new(&program);
            sample.args([&pid.to_string(), &options.seconds.to_string(), "-mayDie", "-file"]).arg(&profile);
            sample.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            // It ends by itself soon after the command.
            watcher = Some(std::thread::spawn(move || child::measure(sample, Some(limit + Duration::from_secs(60)))));
        }
    })
    .with_context(|| format!("{}", asked[0].display()))?;
    if let Some(watcher) = watcher {
        let sampled = watcher.join().ok().and_then(Result::ok);
        if let Some(problem) = sampled.map_or(Some("did not run".to_owned()), |sampled| sampled.problem()) {
            measure.notes.push(format!("sample {problem}. A command that ends at once has nothing to be seen"));
        }
    }
    drop(power);
    finished.record(&mut measure);
    if powers.exists() {
        let text = std::fs::read(&powers).with_context(|| format!("{}", powers.display()))?;
        read_power(&plist::all(&text), &mut measure);
    }
    if profiler != Profiler::Sample {
        measure.notes.push("The times have those of the profiler inside".into());
    }
    if profile.exists() {
        measure = measure.label("profile", scrub(&profile.display().to_string()));
    } else {
        measure.failed("no profile");
    }
    drop(held);
    measure.print()?;
    Ok(measure.failures.is_empty())
}

/// What the chip draws, if we are root already. Nobody is asked for a password.
fn powermetrics(to: &Path, measure: &mut Measure) -> Option<Background> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    if !rustix::process::geteuid().is_root() {
        measure.notes.push("Without root there is nothing of powermetrics".into());
        return None;
    }
    let mut command = Command::new("/usr/bin/powermetrics");
    command.args(["-f", "plist", "-i", "1000", "-b", "0", "-s", "cpu_power,gpu_power,ane_power,thermal", "-o"]);
    command.arg(to).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    Background::start(command).map_err(|problem| measure.failed(format!("powermetrics: {problem}"))).ok()
}

/// The power is an estimate of Apple, and its names are not documented: what is not there is not there.
fn read_power(samples: &[serde_json::Value], measure: &mut Measure) {
    for sample in samples {
        for (field, name) in [
            ("combined_power", "power_w"),
            ("cpu_power", "cpu_power_w"),
            ("gpu_power", "gpu_power_w"),
            ("ane_power", "ane_power_w"),
        ] {
            if let Some(milliwatts) = sample["processor"][field].as_f64() {
                measure.sample(name, Unit::Watts, milliwatts / 1e3);
            }
        }
        let level = match sample["thermal_pressure"].as_str() {
            Some("Nominal") => 0.0,
            Some("Moderate") => 1.0,
            Some("Heavy") => 2.0,
            Some("Trapping" | "Sleeping") => 3.0,
            _ => continue,
        };
        measure.sample("thermal_level", Unit::Count, level);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_powermetrics_says_and_what_it_does_not() {
        let mut measure = Measure::new("x");
        let one = json!({"processor": {"combined_power": 12500.0, "cpu_power": 12000}, "thermal_pressure": "Heavy"});
        read_power(&[one, json!({"other": 1}), json!([])], &mut measure);
        assert_eq!(measure.metrics["power_w"].samples, [12.5]);
        assert_eq!(measure.metrics["cpu_power_w"].samples, [12.0]);
        assert_eq!(measure.metrics["thermal_level"].samples, [2.0]);
        assert!(!measure.metrics.contains_key("gpu_power_w"));
    }

    #[test]
    fn each_profiler_gets_the_command_whole() {
        let command: Vec<OsString> = vec!["prog".into(), "--flag".into(), "a b".into()];
        for profiler in [Profiler::Samply, Profiler::Xctrace, Profiler::Perf] {
            let whole = profiler.around(Path::new("/bin/p"), Path::new("/out"), &command);
            let arguments: Vec<_> = whole.get_args().collect();
            assert!(arguments.ends_with(&["--".as_ref(), "prog".as_ref(), "--flag".as_ref(), "a b".as_ref()]));
            assert!(arguments.contains(&"/out".as_ref()));
        }
        let plain = Profiler::Sample.around(Path::new("/bin/p"), Path::new("/out"), &command);
        assert_eq!((plain.get_program().to_str(), plain.get_args().count()), (Some("prog"), 2));
    }
}
