//! Two clocks, because one is not enough.
//!
//! The monotonic one never goes back, so durations come from it. It is the same for every program of a machine until it
//! starts again, which is what lets us put the events of a profiler, a hook and a harness on one line. UTC jumps when
//! somebody sets the clock, and it is what two machines have in common.

use jiff::Timestamp;
use rustix::time::{ClockId, clock_gettime};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::time::Duration;

/// One moment, on both clocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    /// Nanoseconds of the monotonic clock of this machine. Only good next to another one of the same start.
    pub mono_ns: u64,
    /// The time of day, in UTC.
    pub utc: Timestamp,
}

impl Stamp {
    /// How long after `earlier` this is, by the monotonic clock. Zero if it was before.
    pub fn since(&self, earlier: Stamp) -> Duration {
        Duration::from_nanos(self.mono_ns.saturating_sub(earlier.mono_ns))
    }

    /// The same moment, some time later on both clocks.
    pub fn plus(&self, time: Duration) -> Stamp {
        let nanos = u64::try_from(time.as_nanos()).unwrap_or(u64::MAX);
        Stamp { mono_ns: self.mono_ns.saturating_add(nanos), utc: self.utc.saturating_add(time).unwrap_or(self.utc) }
    }
}

/// Where the time comes from, so that tests can bring their own.
pub trait Clock: Send + Sync {
    /// Now, on both clocks.
    fn now(&self) -> Stamp;
}

/// The clocks of the system.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Stamp {
        let mono = clock_gettime(ClockId::Monotonic);
        let mono_ns =
            u64::try_from(mono.tv_sec).unwrap_or(0) * 1_000_000_000 + u64::try_from(mono.tv_nsec).unwrap_or(0);
        Stamp { mono_ns, utc: Timestamp::now() }
    }
}

/// A clock that only moves when somebody moves it.
#[derive(Debug)]
pub struct ManualClock(Mutex<Stamp>);

impl ManualClock {
    /// Starts at a moment that is easy to read: one second after the start of the machine, on 24 December 2026.
    pub fn new() -> Self {
        let utc = Timestamp::from_second(1_798_070_400).expect("a second of 2026 is a time");
        Self(Mutex::new(Stamp { mono_ns: 1_000_000_000, utc }))
    }

    /// Lets some time go by.
    pub fn advance(&self, time: Duration) {
        let mut now = self.0.lock().expect("nobody panics while they hold it");
        *now = now.plus(time);
    }
}

impl Default for ManualClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Stamp {
        *self.0.lock().expect("nobody panics while they hold it")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_monotonic_clock_goes_forward() {
        let first = SystemClock.now();
        std::thread::sleep(Duration::from_millis(2));
        let second = SystemClock.now();
        assert!(second.since(first) >= Duration::from_millis(2));
        assert_eq!(first.since(second), Duration::ZERO);
    }

    #[test]
    fn it_is_the_same_clock_for_every_program() {
        // A child reads the clock between two readings of ours. `python3` is on every machine that runs these tests.
        let before = SystemClock.now().mono_ns;
        let output = std::process::Command::new("python3")
            .args(["-c", "import time; print(time.clock_gettime_ns(time.CLOCK_MONOTONIC))"])
            .output();
        let Ok(output) = output else { return };
        let after = SystemClock.now().mono_ns;
        let theirs: u64 = String::from_utf8_lossy(&output.stdout).trim().parse().unwrap();
        assert!((before..=after).contains(&theirs), "{before} {theirs} {after}");
    }

    #[test]
    fn utc_is_written_as_people_write_it() {
        let clock = ManualClock::new();
        clock.advance(Duration::from_millis(1500));
        let text = serde_json::to_string(&clock.now()).unwrap();
        assert_eq!(text, r#"{"mono_ns":2500000000,"utc":"2026-12-24T00:00:01.5Z"}"#);
        assert_eq!(serde_json::from_str::<Stamp>(&text).unwrap(), clock.now());
    }
}
