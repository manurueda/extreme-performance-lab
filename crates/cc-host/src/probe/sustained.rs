//! The same work for a while. A laptop is fast for a minute, and what counts for a long build is what comes after.

use super::work::Work;
use super::{median, state, threads};
use crate::{Sampler, sys};
use anyhow::Result;
use clap::Args;
use lab_core::event::Thermal;
use lab_core::lab::Lab;
use lab_core::measure::{Measure, Unit};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// How to ask it.
#[derive(Debug, Args)]
pub struct Options {
    /// For how long, in seconds. Heat needs minutes.
    #[arg(long, default_value_t = 300, value_parser = clap::value_parser!(u64).range(1..=86_400))]
    seconds: u64,
    /// How many threads work. Without it, one for each processor.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=1024))]
    threads: Option<u32>,
    /// How long each sample is, in milliseconds.
    #[arg(long, default_value_t = 1000, value_parser = clap::value_parser!(u64).range(100..=60_000))]
    every_ms: u64,
}

/// What the whole program has used until now.
#[derive(Clone, Copy)]
struct Used {
    energy_mj: Option<f64>,
    performance_share: Option<(u64, u64)>,
}

#[cfg(target_os = "macos")]
fn used() -> Used {
    let all = sys::process::counters(std::process::id()).unwrap_or_default();
    let counts = all.energy_nj > 0;
    Used {
        energy_mj: counts.then(|| all.energy_nj as f64 / 1e6),
        performance_share: counts.then_some((all.performance_ns, all.cpu_ns)),
    }
}

/// On Linux only root knows the energy, and it is that of the whole chip.
#[cfg(target_os = "linux")]
fn used() -> Used {
    Used { energy_mj: sys::chip_energy_uj().map(|energy| energy as f64 / 1e3), performance_share: None }
}

pub(super) fn run(options: &Options, lab: &Lab) -> Result<bool> {
    let threads = options.threads.map_or_else(threads, |count| count as usize);
    let mut measure = state(Measure::new("host.sustained")).label("threads", threads.to_string());
    let (units, over) = (AtomicU64::new(0), AtomicBool::new(false));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut work = Work::new();
                while !over.load(Ordering::Relaxed) {
                    work.unit();
                    units.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        observe(options, &mut Sampler::new(lab.root()), &units, &mut measure);
        over.store(true, Ordering::Relaxed);
    });
    let speeds = measure.metrics.get("work_per_s").map(|series| series.samples.clone()).unwrap_or_default();
    match kept(&speeds) {
        Some(kept) => measure.sample("speed_kept_ratio", Unit::Ratio, kept),
        None => measure
            .notes
            .push(format!("speed_kept_ratio is unknown: it needs {ENOUGH} samples and there are {}", speeds.len())),
    }
    measure.notes.push(
        "A unit of work is about 0.1 ms of one core. speed_kept_ratio: the last quarter against the first".into(),
    );
    measure.print()?;
    Ok(true)
}

fn observe(options: &Options, sampler: &mut Sampler, units: &AtomicU64, measure: &mut Measure) {
    let every = Duration::from_millis(options.every_ms);
    let end = Instant::now() + Duration::from_secs(options.seconds);
    let mut before = (Instant::now(), units.load(Ordering::Relaxed), used());
    while before.0 < end {
        // From the last sample, and not from now: to look at the machine takes a while too.
        std::thread::sleep((before.0 + every).min(end).saturating_duration_since(Instant::now()));
        let now = (Instant::now(), units.load(Ordering::Relaxed), used());
        let seconds = (now.0 - before.0).as_secs_f64();
        measure.sample("work_per_s", Unit::PerSecond, (now.1 - before.1) as f64 / seconds);
        if let (Some(now), Some(before)) = (now.2.energy_mj, before.2.energy_mj)
            && now >= before
        {
            measure.sample("energy_mj", Unit::Millijoules, now - before);
            measure.sample("power_w", Unit::Watts, (now - before) / 1e3 / seconds);
        }
        if let (Some(now), Some(before)) = (now.2.performance_share, before.2.performance_share) {
            let cpu = now.1.saturating_sub(before.1);
            if cpu > 0 {
                let share = now.0.saturating_sub(before.0) as f64 / cpu as f64;
                measure.sample("performance_core_ratio", Unit::Ratio, share.min(1.0));
            }
        }
        let host = sampler.sample();
        if let Some(cpu) = host.cpu {
            measure.sample("cpu_ratio", Unit::Ratio, cpu);
        }
        if let Some(temperature) = host.temperature_c {
            measure.sample("temperature_c", Unit::Celsius, temperature);
        }
        if let Some(thermal) = host.thermal {
            let level = match thermal {
                Thermal::Nominal => 0.0,
                Thermal::Fair => 1.0,
                Thermal::Serious => 2.0,
                Thermal::Critical => 3.0,
            };
            measure.sample("thermal_level", Unit::Count, level);
        }
        before = now;
    }
}

/// With fewer samples, a quarter of them is only one, and says nothing.
const ENOUGH: usize = 8;

/// How much of the speed of the first quarter is left in the last one. Nothing with fewer samples than [`ENOUGH`].
fn kept(speeds: &[f64]) -> Option<f64> {
    if speeds.len() < ENOUGH {
        return None;
    }
    let quarter = speeds.len() / 4;
    let (first, last) = (median(&speeds[..quarter])?, median(&speeds[speeds.len() - quarter..])?);
    (first > 0.0).then(|| last / first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_of_the_speed() {
        assert_eq!(kept(&[100.0, 100.0, 90.0, 80.0, 70.0, 60.0, 50.0, 50.0]), Some(0.5));
        assert_eq!(kept(&[100.0; 7]), None);
    }
}
