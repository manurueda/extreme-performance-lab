//! The same round trips for hours: one line for each interval, and one more each time that the network changes.

use crate::arm::{Arm, Place, Site, Step};
use crate::dns::{self, Resolver};
use crate::path::{Way, With};
use crate::plan::{self, Plan};
use crate::reach::{self, Interface};
use crate::units::ms;
use lab_core::Observed;
use lab_core::lab::Lab;
use lab_core::measure::{Measure, Unit};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, SystemTime};
use tokio::time::Instant;

/// How to watch.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// The time between a line and the next.
    pub interval: Duration,
    /// How many intervals. Nothing: until somebody stops it.
    pub intervals: Option<u64>,
    /// How many round trips in each interval, spread over half of it.
    pub tries: u32,
    /// How to make them.
    pub with: With,
}

/// What we see of the network from here. When it is not the same as before, something has changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Situation {
    route: Observed<reach::Route>,
    way: Observed<Interface>,
    address: Option<IpAddr>,
}

impl Situation {
    /// The one of now, for whoever is there.
    pub fn toward(to: IpAddr) -> Self {
        let reach = reach::now();
        let route = if to.is_ipv4() { reach.ipv4 } else { reach.ipv6 };
        Self { route, way: reach::toward(to), address: reach::local_address(to).ok() }
    }

    /// Without any address, because the line may be shown to others.
    fn say(&self) -> String {
        match self.way.value() {
            Some(way) => format!("{} ({})", way.kind.as_str(), way.name),
            None => "none".to_owned(),
        }
    }

    /// The line that says what changed, if something did.
    pub fn change(&self, now: &Self, host: &str, site: &Site) -> Option<Measure> {
        if self == now {
            return None;
        }
        let mut line = Measure::new("net.change")
            .label("host", host)
            .label("site", site.name.as_deref().unwrap_or("unknown"))
            .label("at", jiff::Timestamp::now().to_string())
            .label("from", self.say())
            .label("to", now.say());
        if self.way == now.way {
            line.notes.push("the same interface, with another address or another router".to_owned());
        }
        Some(line)
    }
}

struct Watched {
    place: Place,
    with: With,
    before: Option<Situation>,
}

/// Watches these places, and gives each line to `tell`. It says whether somebody stopped it.
pub async fn run(
    places: Vec<Place>,
    options: Options,
    site: &Site,
    stop: &mut (impl Future<Output = ()> + Unpin),
    tell: &mut impl FnMut(&Measure) -> io::Result<()>,
) -> io::Result<bool> {
    let mut all: Vec<_> = places.into_iter().map(|place| Watched { place, with: options.with, before: None }).collect();
    let mut due = Instant::now();
    let mut turn = 0;
    let (mut by_utc, mut by_clock) = (SystemTime::now(), Instant::now());
    while options.intervals.is_none_or(|most| turn < most) {
        tokio::select! {
            () = tokio::time::sleep_until(due) => {}
            () = &mut *stop => return Ok(true),
        }
        // The clock that we wait with may stand still while the computer sleeps, and the other one does not.
        let slept = by_utc.elapsed().unwrap_or_default().saturating_sub(by_clock.elapsed());
        (by_utc, by_clock) = (SystemTime::now(), Instant::now());
        let late = Instant::now().saturating_duration_since(due);

        let at = jiff::Timestamp::now().to_string();
        let mut arms = Vec::new();
        for watched in &mut all {
            let host = watched.place.target.host.clone();
            // The name is looked up again each time, because another network may have another answer for it.
            let family = dns::Family::of(watched.place.address.ip());
            let mut found = None;
            if watched.place.target.literal().is_none() {
                let place = &watched.place;
                let work = dns::resolve(Resolver::System, &host, family, None, place.limit);
                let result = tokio::select! {
                    result = work => result,
                    () = &mut *stop => return Ok(true),
                };
                if let Ok((answer, _)) = &result
                    && !answer.addresses.contains(&place.address.ip())
                {
                    watched.place.address = SocketAddr::new(answer.addresses[0], place.target.port);
                }
                found = Some(result);
            }
            let now = Situation::toward(watched.place.address.ip());
            if let Some(change) = watched.before.as_ref().and_then(|before| before.change(&now, &host, site)) {
                tell(&change)?;
            }
            watched.before = Some(now);
            // The sockets are new each time: one from before a change goes on using what is no longer there.
            let chosen = tokio::select! {
                chosen = Way::choose(watched.with, &watched.place) => chosen,
                () = &mut *stop => return Ok(true),
            };
            let (way, why, broken) = match chosen {
                Ok((way, why)) => {
                    // Once echoes have come back they are used for good, so that the lines can be compared.
                    if let Way::Icmp(_) = way {
                        watched.with = With::Icmp;
                    }
                    (way, why, None)
                }
                Err(failure) => (Way::Tcp, None, Some(failure)),
            };
            let mut arm = Arm::new(Step::Path { place: watched.place.clone(), way }, site);
            arm.measure.probe = "net.watch".to_owned();
            arm.measure.labels.insert("at".to_owned(), at.clone());
            arm.measure.labels.insert("interval".to_owned(), turn.to_string());
            arm.measure.notes.extend(why);
            arm.measure.notes.extend(broken.map(|failure| format!("with connections: no echoes now ({failure})")));
            match found {
                Some(Ok((_, took))) => arm.measure.sample("resolve_ms", Unit::Ms, ms(took)),
                Some(Err(failure)) => arm.measure.notes.push(format!("the name was not found this time: {failure}")),
                None => {}
            }
            if turn > 0 && slept > options.interval.max(Duration::from_secs(2)) {
                arm.measure.notes.push(format!("the computer slept {} s before this", slept.as_secs()));
            } else if late > options.interval {
                arm.measure.notes.push(format!("this began {} s late", late.as_secs()));
            }
            arms.push(arm);
        }
        let every = options.interval / 2 / options.tries.max(1);
        let outcome = plan::run(&mut arms, Plan { rounds: options.tries, every, seed: turn }, stop).await;
        for arm in &arms {
            tell(&arm.measure)?;
        }
        if outcome.stopped {
            return Ok(true);
        }
        due += options.interval;
        // After a long sleep it goes on from now, and does not try to do all that it missed.
        if due < Instant::now() {
            due = Instant::now();
        }
        turn += 1;
    }
    Ok(false)
}

/// The names that somebody gave to the place where this lab is, and to who gives each connection.
pub fn site(said: Option<String>, lab: Option<&std::path::Path>) -> Result<Site, lab_core::Error> {
    let config = Lab::find(lab)?.config;
    Ok(Site { name: said.or(config.site), isp: config.isp })
}

/// The metric that a line of a watch is about.
pub const METRIC: &str = "rtt_ms";

/// The part of a line that people read.
pub fn brief(line: &Measure) -> String {
    let label = |name: &str| line.labels.get(name).map_or("unknown", String::as_str);
    if line.probe == "net.change" {
        return format!("{}  the network changed: {} -> {}", label("at"), label("from"), label("to"));
    }
    let one = |name: &str| line.metrics.get(name).and_then(|series| crate::units::median(&series.samples));
    let trip = one(METRIC).map_or("nothing came back".to_owned(), |trip| format!("{trip:.2} ms"));
    let jitter = one("jitter_ms").map_or("unknown".to_owned(), |jitter| format!("{jitter:.2} ms"));
    let loss = one("loss_ratio").unwrap_or(1.0) * 100.0;
    format!("{}  {}  {trip}, jitter {jitter}, lost {loss:.0}%  {}", label("at"), label("host"), label("network"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_said_once_and_without_addresses() {
        let here = Situation::toward([127, 0, 0, 1].into());
        let site = Site { name: Some("Madrid".to_owned()), ..Site::default() };
        assert_eq!(here.change(&here.clone(), "example.com", &site), None);
        let mut moved = here.clone();
        moved.address = Some([192, 0, 2, 77].into());
        let line = here.change(&moved, "example.com", &site).unwrap();
        assert_eq!(line.notes.len(), 1);
        moved.way = Observed::unknown("gone");
        let line = here.change(&moved, "example.com", &site).unwrap();
        assert_eq!(line.labels["to"], "none");
        assert!(!serde_json::to_string(&line).unwrap().contains("192.0.2.77"));
        assert!(brief(&line).contains("the network changed: loopback"));
    }

    #[test]
    fn a_line_where_nothing_came_back_does_not_look_like_a_fast_one() {
        let mut line = Measure::new("net.watch").label("host", "example.com");
        line.failed("timed out");
        crate::path::finish(&mut line);
        assert!(brief(&line).contains("nothing came back, jitter unknown, lost 100%"), "{}", brief(&line));
    }
}
