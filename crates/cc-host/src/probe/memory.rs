//! More and more memory. It stops well before the machine has to choose whom to end.

use super::state;
use crate::sys;
use anyhow::{Result, bail};
use clap::Args;
use lab_core::event::Pressure;
use lab_core::measure::{Measure, Unit};
use std::time::Instant;

const MIB: u64 = 1 << 20;

/// How to ask it.
#[derive(Debug, Args)]
pub struct Options {
    /// How much more each time, in MiB.
    #[arg(long, default_value_t = 512, value_parser = clap::value_parser!(u64).range(1..=65_536))]
    step_mib: u64,
    /// The most that it takes, in MiB. Without it, half of the memory of the machine.
    #[arg(long, value_parser = clap::value_parser!(u64).range(1..))]
    max_mib: Option<u64>,
    /// What it always leaves free, in MiB. Without it, a tenth of the memory of the machine, and 1024 at least.
    #[arg(long)]
    leave_mib: Option<u64>,
}

/// How the machine is before a step.
#[derive(Debug, Clone, Copy)]
struct Now {
    available: Option<u64>,
    pressure: Option<Pressure>,
    swap_used: Option<u64>,
}

/// What we do not go past.
#[derive(Debug, Clone, Copy)]
struct Limits {
    most: u64,
    leave: u64,
    /// What was in swap at the beginning.
    swap: u64,
}

impl Limits {
    /// Why not to take `step` more, when there are `taken` already.
    fn stop(&self, now: &Now, taken: u64, step: u64) -> Option<&'static str> {
        if taken + step > self.most {
            return Some("the limit that was asked for");
        }
        if now.pressure.is_some_and(|pressure| pressure > Pressure::Normal) {
            return Some("the system is short of memory");
        }
        // Without this number we would go on blind.
        let Some(available) = now.available else { return Some("the system does not say how much is free") };
        if available < self.leave.saturating_add(step) {
            return Some("what has to stay free");
        }
        (now.swap_used.unwrap_or(0) > self.swap + 256 * MIB).then_some("the system has begun to swap")
    }
}

fn now() -> Now {
    let memory = sys::memory();
    Now { available: memory.available, pressure: memory.pressure, swap_used: memory.swap_used }
}

pub(super) fn run(options: &Options) -> Result<bool> {
    let Some(total) = sys::memory().total else { bail!("the system does not say how much memory there is") };
    let step = options.step_mib * MIB;
    let limits = Limits {
        most: options.max_mib.map_or(total / 2, |most| most.saturating_mul(MIB)),
        leave: options.leave_mib.map_or((total / 10).max(1024 * MIB), |leave| leave.saturating_mul(MIB)),
        swap: now().swap_used.unwrap_or(0),
    };
    let mut measure = state(Measure::new("host.memory"));
    let mut taken: Vec<Vec<u64>> = Vec::new();
    let mut seed = 1;
    let why = loop {
        let before = now();
        let bytes = taken.len() as u64 * step;
        if let Some(why) = limits.stop(&before, bytes, step) {
            break why;
        }
        let words = usize::try_from(step / 8)?;
        let mut block: Vec<u64> = Vec::new();
        if block.try_reserve_exact(words).is_err() {
            break "the system gives no more";
        }
        // Bytes that cannot be compressed, or else a Mac would keep nearly nothing.
        let began = Instant::now();
        block.extend((0..words).map(|_| next(&mut seed)));
        measure.sample("first_touch_bytes_per_s", Unit::BytesPerSecond, step as f64 / began.elapsed().as_secs_f64());
        taken.push(block);
        let began = Instant::now();
        std::hint::black_box(taken.iter().flatten().fold(0_u64, |sum, word| sum.wrapping_add(*word)));
        let all = bytes + step;
        measure.sample("read_all_bytes_per_s", Unit::BytesPerSecond, all as f64 / began.elapsed().as_secs_f64());
        measure.sample("taken_bytes", Unit::Bytes, all as f64);
        let after = now();
        if let Some(available) = after.available {
            measure.sample("memory_available_bytes", Unit::Bytes, available as f64);
        }
        if let Some(swap) = after.swap_used {
            measure.sample("swap_used_bytes", Unit::Bytes, swap as f64);
        }
    };
    let mut measure = measure.label("stopped_by", why);
    if taken.is_empty() {
        measure.failed(why);
    }
    measure.print()?;
    Ok(!taken.is_empty())
}

/// Numbers without any order (xorshift).
fn next(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stops_before_it_hurts() {
        let limits = Limits { most: 1000 * MIB, leave: 100 * MIB, swap: 0 };
        let good = Now { available: Some(500 * MIB), pressure: Some(Pressure::Normal), swap_used: Some(0) };
        assert_eq!(limits.stop(&good, 0, 100 * MIB), None);
        assert!(limits.stop(&good, 950 * MIB, 100 * MIB).is_some());
        assert!(limits.stop(&good, 0, 450 * MIB).is_some());
        assert!(limits.stop(&Now { pressure: Some(Pressure::Warning), ..good }, 0, MIB).is_some());
        assert!(limits.stop(&Now { available: None, ..good }, 0, MIB).is_some());
        assert!(limits.stop(&Now { swap_used: Some(300 * MIB), ..good }, 0, MIB).is_some());
    }
}
