//! From the time of day that a source says to our two clocks.

use jiff::Timestamp;
use lab_core::Stamp;
use std::time::Duration;

/// One moment that we saw on both clocks. With it, any other time of day has its place on the monotonic one.
///
/// That is right as long as nobody sets the clock in between, so take a new one from time to time.
#[derive(Debug, Clone, Copy)]
pub struct Anchor(pub Stamp);

impl Anchor {
    /// The moment that somebody says in UTC.
    pub fn at(self, utc: Timestamp) -> Stamp {
        let away = utc.as_nanosecond() - self.0.utc.as_nanosecond();
        let mono = i128::from(self.0.mono_ns) + away;
        Stamp { mono_ns: u64::try_from(mono.max(0)).unwrap_or(u64::MAX), utc }
    }

    /// The moment that somebody says in nanoseconds since 1970. Nothing if there is no such time, and zero is none.
    pub fn at_nanos(self, nanos: u64) -> Option<Stamp> {
        if nanos == 0 {
            return None;
        }
        Timestamp::from_nanosecond(i128::from(nanos)).ok().map(|utc| self.at(utc))
    }
}

/// So much time before this.
pub(crate) fn before(at: Stamp, ms: f64) -> Stamp {
    let time = duration(ms);
    let nanos = u64::try_from(time.as_nanos()).unwrap_or(u64::MAX);
    Stamp { mono_ns: at.mono_ns.saturating_sub(nanos), utc: at.utc.saturating_sub(time).unwrap_or(at.utc) }
}

/// Milliseconds that somebody else wrote. What is not a duration is none, and nothing lasts longer than a year.
pub(crate) fn duration(ms: f64) -> Duration {
    const YEAR: f64 = 365.0 * 86_400_000.0;
    if ms.is_finite() && ms > 0.0 { Duration::from_secs_f64(ms.min(YEAR) / 1000.0) } else { Duration::ZERO }
}

/// The time between two moments, in milliseconds.
pub(crate) fn between(earlier: Stamp, later: Stamp) -> f64 {
    later.since(earlier).as_secs_f64() * 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::Clock;
    use lab_core::clock::ManualClock;

    #[test]
    fn a_time_of_day_has_its_place() {
        let now = ManualClock::new().now();
        let anchor = Anchor(now);
        let later = anchor.at("2026-12-24T00:00:00.25Z".parse().unwrap());
        assert_eq!(later.mono_ns, now.mono_ns + 250_000_000);
        let earlier = anchor.at("2026-12-23T23:59:59.5Z".parse().unwrap());
        assert_eq!(earlier.mono_ns, now.mono_ns - 500_000_000);
        assert_eq!(anchor.at("2020-01-01T00:00:00Z".parse().unwrap()).mono_ns, 0, "before the machine started");
        assert_eq!(anchor.at_nanos(1_798_070_400_000_000_000), Some(now));
        assert_eq!(anchor.at_nanos(0), None);
    }

    #[test]
    fn odd_durations_do_no_harm() {
        let now = ManualClock::new().now();
        assert_eq!(before(now, f64::NAN), now);
        assert_eq!(before(now, -5.0), now);
        assert_eq!(before(now, f64::INFINITY), now);
        assert_eq!(before(now, 1e300).utc.to_string(), "2025-12-24T00:00:00Z");
        assert_eq!(between(before(now, 12.5), now), 12.5);
    }
}
