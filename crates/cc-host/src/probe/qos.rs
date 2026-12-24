//! The same work with each priority. On a Mac the priority also decides which cores it may use, and it is inherited: what
//! a program of the background starts is slow, and nothing says why.

use super::work::Work as Units;
use super::{state, threads};
use crate::child::measure;
use anyhow::{Context, Result};
use clap::Args;
use lab_core::measure::{Measure, Unit};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How to ask it.
#[derive(Debug, Args)]
pub struct Options {
    /// How many times with each priority. They take turns, so that a slow moment is not of only one of them.
    #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u32).range(1..=1000))]
    repeat: u32,
    /// How much work each time. A unit is about 0.1 ms.
    #[arg(long, default_value_t = 3000, value_parser = clap::value_parser!(u64).range(1..=10_000_000))]
    units: u64,
    /// Only while the machine does nothing else, and not again while every processor is busy.
    #[arg(long)]
    only_idle: bool,
    /// The longest that the work may take once, in seconds. A priority that needs more is not asked again with the machine
    /// like that: while every processor is busy, the lowest ones may wait for minutes.
    #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..=3600))]
    longest_s: u64,
}

/// The work, once.
#[derive(Debug, Args)]
pub struct Work {
    #[arg(long)]
    units: u64,
    #[arg(long)]
    class: String,
}

/// The priorities of this system: how we call each one, and with what it is started.
#[cfg(target_os = "macos")]
const CLASSES: [(&str, &[&str]); 7] = [
    ("default", &[]),
    ("user-interactive", &[]),
    ("user-initiated", &[]),
    ("utility", &[]),
    ("background", &[]),
    // What the system does to a whole program from outside, and what it starts inherits.
    ("taskpolicy-utility", &["/usr/sbin/taskpolicy", "-c", "utility"]),
    ("taskpolicy-background", &["/usr/sbin/taskpolicy", "-c", "background"]),
];
#[cfg(target_os = "linux")]
const CLASSES: [(&str, &[&str]); 3] =
    [("default", &[]), ("nice-10", &["nice", "-n", "10"]), ("nice-19", &["nice", "-n", "19"])];

pub(super) fn run(options: &Options) -> Result<bool> {
    let loads: &[bool] = if options.only_idle { &[false] } else { &[false, true] };
    for busy in loads {
        for measure in under(options, *busy)? {
            measure.print()?;
        }
    }
    Ok(true)
}

/// Every priority, while the rest of the machine is `busy` or not.
fn under(options: &Options, busy: bool) -> Result<Vec<Measure>> {
    let load = if busy { "busy" } else { "idle" };
    let mut all: Vec<Measure> = CLASSES
        .iter()
        .map(|(class, _)| state(Measure::new("host.qos")).label("class", *class).label("load", load))
        .collect();
    let over = AtomicBool::new(false);
    let mut waits = [false; CLASSES.len()];
    std::thread::scope(|scope| {
        for _ in 0..if busy { threads() } else { 0 } {
            scope.spawn(|| {
                let mut work = Units::new();
                while !over.load(Ordering::Relaxed) {
                    work.unit();
                }
            });
        }
        let done = (0..options.repeat as usize).try_for_each(|round| {
            (0..CLASSES.len()).try_for_each(|turn| -> Result<()> {
                // Each round begins with another one.
                let at = (round + turn) % CLASSES.len();
                if !waits[at] {
                    waits[at] = !once(options, at, &mut all[at])?;
                }
                Ok(())
            })
        });
        over.store(true, Ordering::Relaxed);
        done
    })?;
    for (measure, _) in all.iter_mut().zip(waits).filter(|(_, waits)| *waits) {
        measure.notes.push(format!("once it took more than {} s, and nobody asked again", options.longest_s));
    }
    Ok(all)
}

/// Does the work once with this priority. It says whether that took a time that somebody can wait for.
fn once(options: &Options, at: usize, to: &mut Measure) -> Result<bool> {
    let (class, with) = CLASSES[at];
    let ours = std::env::current_exe().context("where this program is")?;
    let mut command = match with {
        [] => Command::new(ours),
        [program, arguments @ ..] => {
            let mut command = Command::new(program);
            command.args(arguments).arg(ours);
            command
        }
    };
    command.args(["probe", "work", "--units", &options.units.to_string(), "--class", class]);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let longest = Duration::from_secs(options.longest_s);
    let finished = measure(command, Some(longest)).with_context(|| format!("work as {class}"))?;
    if let Some(problem) = finished.problem() {
        to.failed(problem);
        return Ok(!finished.timed_out);
    }
    let said = String::from_utf8_lossy(&finished.stdout);
    let Ok(took) = said.trim().parse::<f64>() else {
        to.failed("said something else");
        return Ok(true);
    };
    to.sample("work_ms", Unit::Ms, took);
    to.sample("user_ms", Unit::Ms, crate::child::ms(finished.user));
    if let Some(counters) = finished.counters {
        if let Some(energy) = counters.energy_mj {
            to.sample("energy_mj", Unit::Millijoules, energy);
        }
        if let Some(share) = counters.performance_share {
            to.sample("performance_core_ratio", Unit::Ratio, share);
        }
    }
    Ok(true)
}

/// Does the work, and prints how long it took in milliseconds.
pub(super) fn work(options: &Work) -> Result<bool> {
    take(&options.class)?;
    let mut work = Units::new();
    let began = Instant::now();
    (0..options.units).for_each(|_| work.unit());
    let took = began.elapsed();
    std::hint::black_box(work.result());
    println!("{}", crate::child::ms(took));
    Ok(true)
}

/// Takes the priority with this name, if it is one that a thread takes for itself.
#[cfg(target_os = "macos")]
fn take(class: &str) -> Result<()> {
    let class = match class {
        "user-interactive" => libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE,
        "user-initiated" => libc::qos_class_t::QOS_CLASS_USER_INITIATED,
        "utility" => libc::qos_class_t::QOS_CLASS_UTILITY,
        "background" => libc::qos_class_t::QOS_CLASS_BACKGROUND,
        _ => return Ok(()),
    };
    // SAFETY: it takes two numbers, and changes only this thread.
    match unsafe { libc::pthread_set_qos_class_self_np(class, 0) } {
        0 => Ok(()),
        problem => Err(std::io::Error::from_raw_os_error(problem)).context("the system does not give that priority"),
    }
}

/// Here whoever starts it says it.
#[cfg(target_os = "linux")]
fn take(_: &str) -> Result<()> {
    Ok(())
}
