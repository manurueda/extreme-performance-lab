//! How far a server is, and how steady the way there and back.

use crate::arm::Place;
use crate::failure::{Failure, within};
use crate::icmp::Pinger;
use crate::tcp;
use crate::units::{median, ms};
use lab_core::measure::{Measure, Unit};
use std::time::Duration;

/// How a round trip is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum With {
    /// Echoes if the system lets us and the server answers them, and if not, connections.
    Auto,
    /// Echoes, as `ping` does.
    Icmp,
    /// Opening a connection and closing it.
    Tcp,
}

/// What makes the round trips to one server.
#[derive(Debug)]
pub enum Way {
    /// Echoes.
    Icmp(Pinger),
    /// Connections.
    Tcp,
}

/// A connection whose first packet is lost tries again after one second, and would look like a slow one.
pub const BEFORE_RETRY: Duration = Duration::from_millis(950);

impl Way {
    /// Chooses, and says why if it is not echoes.
    pub async fn choose(with: With, place: &Place) -> Result<(Self, Option<String>), Failure> {
        if with == With::Tcp {
            return Ok((Self::Tcp, None));
        }
        let mut pinger = match Pinger::open(place.address.ip(), place.via.as_ref()) {
            Ok(pinger) => pinger,
            Err(problem) if with == With::Icmp => return Err(Failure::io(&problem)),
            Err(problem) => return Ok((Self::Tcp, Some(format!("with connections: no echoes here ({problem})")))),
        };
        if with == With::Icmp {
            return Ok((Self::Icmp(pinger), None));
        }
        for _ in 0..3 {
            if pinger.ping(place.limit.min(BEFORE_RETRY)).await.is_ok() {
                return Ok((Self::Icmp(pinger), None));
            }
        }
        Ok((Self::Tcp, Some("with connections: the server does not answer echoes".to_owned())))
    }

    /// What to write in the label.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Icmp(_) => "icmp",
            Self::Tcp => "tcp",
        }
    }

    /// One there and back.
    pub async fn once(&mut self, place: &Place) -> Result<Duration, Failure> {
        match self {
            Self::Icmp(pinger) => pinger.ping(place.limit).await,
            Self::Tcp => {
                let start = tokio::time::Instant::now();
                let limit = place.limit.min(BEFORE_RETRY);
                match within(limit, tcp::connect(place.address, place.via.as_ref())).await {
                    Ok((_, took)) => Ok(took),
                    // Somebody said no, and saying it took one round trip too.
                    Err(failure) if failure.0 == "refused" => Ok(start.elapsed()),
                    Err(failure) => Err(failure),
                }
            }
        }
    }
}

/// Works out what only all the round trips together say, and adds it to the measure.
pub fn finish(measure: &mut Measure) {
    let trips = measure.metrics.get("rtt_ms").map(|series| series.samples.clone()).unwrap_or_default();
    let lost: u64 = measure.failures.values().sum();
    let tries = trips.len() as u64 + lost;
    if tries == 0 {
        return;
    }
    measure.sample("loss_ratio", Unit::Ratio, lost as f64 / tries as f64);
    measure.sample("stable_ratio", Unit::Ratio, stable(&trips) as f64 / tries as f64);
    if let Some(jitter) = jitter(&trips) {
        measure.sample("jitter_ms", Unit::Ms, jitter);
    }
}

/// The jitter of RFC 3550: how much each one differs from the one before, smoothed over the last 16. That RFC looks at
/// one direction, and here it is there and back, because the other clock is not ours.
pub fn jitter(trips: &[f64]) -> Option<f64> {
    (trips.len() > 1).then(|| {
        trips.windows(2).fold(0.0, |jitter, two| {
            let difference = (two[1] - two[0]).abs();
            jitter + (difference - jitter) / 16.0
        })
    })
}

/// How many took no more than one and a half times what the one in the middle took, or than 1 ms more.
fn stable(trips: &[f64]) -> usize {
    let Some(middle) = median(trips) else { return 0 };
    let limit = (middle * 1.5).max(middle + ms(Duration::from_millis(1)));
    trips.iter().filter(|trip| **trip <= limit).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jitter_is_the_one_of_the_rfc() {
        assert_eq!(jitter(&[10.0]), None);
        assert_eq!(jitter(&[10.0, 10.0, 10.0]), Some(0.0));
        // By hand: 16/16 = 1, and then 1 + (0 - 1)/16.
        assert_eq!(jitter(&[10.0, 26.0, 26.0]), Some(0.9375));
        // One that always jumps by the same ends up saying that.
        let jumps: Vec<f64> = (0..400).map(|n| if n % 2 == 0 { 10.0 } else { 14.0 }).collect();
        assert!((jitter(&jumps).unwrap() - 4.0).abs() < 1e-6);
    }

    #[test]
    fn what_is_lost_counts_against_the_way() {
        let mut measure = Measure::new("net.path");
        for trip in [20.0, 21.0, 20.0, 19.0, 60.0, 20.0, 22.0] {
            measure.sample("rtt_ms", Unit::Ms, trip);
        }
        measure.failed("timed out");
        finish(&mut measure);
        assert_eq!(measure.metrics["loss_ratio"].samples, [0.125]);
        assert_eq!(measure.metrics["stable_ratio"].samples, [0.75]);
        let mut nothing = Measure::new("net.path");
        nothing.failed("timed out");
        finish(&mut nothing);
        assert_eq!(nothing.metrics["loss_ratio"].samples, [1.0]);
        assert_eq!(nothing.metrics["stable_ratio"].samples, [0.0]);
        assert!(!nothing.metrics.contains_key("jitter_ms"));
    }
}
