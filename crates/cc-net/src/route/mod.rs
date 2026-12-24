//! Which way packets go: every hop between this computer and a server, how long each one takes, and where it stops
//! answering.
//!
//! A packet says how many hops it may make, and whoever takes the last one tells us so. We send one that may make one
//! hop, then two, and so on. Nobody has to answer: many do not, and servers often are among them.
//!
//! The addresses of the hops are about where somebody is. A record gets a fingerprint of each one, with the key of this
//! lab: without a key, anybody could try all the addresses that there are until one has the same.

use crate::arm::Place;
use crate::failure::Failure;
use crate::units::{median, ms};
use lab_core::measure::{Measure, Unit};
use lab_core::private::Sealer;
use lab_core::say;
use std::net::IpAddr;
use std::time::Duration;

#[cfg(target_os = "linux")]
mod queue;
#[cfg(target_os = "linux")]
use queue as here;
#[cfg(any(not(target_os = "linux"), test))]
mod output;
#[cfg(not(target_os = "linux"))]
mod system;
#[cfg(not(target_os = "linux"))]
use system as here;

/// How many hops are tried at most. Hardly anything in the world is farther.
pub const MOST: usize = 30;

/// After so many hops in a row without an answer, nobody waits for more.
pub const QUIET: usize = 5;

/// What the packets are.
pub const WITH: &str = here::WITH;

/// What whoever reads the numbers has to know of how they were made.
pub const HOW: &str = here::HOW;

/// What came back from one hop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hop {
    /// Nothing.
    Silent,
    /// An answer.
    Answered {
        /// Whose. It does not go in any record.
        from: IpAddr,
        /// How long after sending the packet.
        took: Duration,
    },
}

/// Why there are no more hops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// The last one is the server.
    Reached,
    /// The last one says that there is no way further.
    Refused,
    /// Nobody answers any more.
    Silent,
    /// There were as many as [`MOST`].
    Far,
}

/// The way that the packets went once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walk {
    /// The hops, from the nearest one.
    pub hops: Vec<Hop>,
    /// Why there are no more.
    pub end: End,
}

/// Puts a walk together, hop by hop, and knows when it is over.
#[derive(Debug, Default)]
struct Walker {
    hops: Vec<Hop>,
}

impl Walker {
    /// The number of the next hop.
    fn next(&self) -> usize {
        self.hops.len() + 1
    }

    /// Adds a hop. If there is nothing more to ask, it gives the walk.
    fn add(&mut self, hop: Hop, end: Option<End>) -> Option<Walk> {
        self.hops.push(hop);
        let quiet = self.hops.iter().rev().take_while(|hop| **hop == Hop::Silent).count();
        let end = end.or((quiet >= QUIET).then_some(End::Silent)).or((self.hops.len() >= MOST).then_some(End::Far))?;
        Some(Walk { hops: std::mem::take(&mut self.hops), end })
    }
}

/// Asks every hop once.
pub async fn walk(place: &Place) -> Result<Walk, Failure> {
    here::walk(place).await
}

impl Walk {
    /// Adds what this walk says to the measure, and gives the round trip to the server, if it answered.
    pub fn record(&self, measure: &mut Measure) -> Result<Duration, Failure> {
        let last = self.hops.iter().rposition(|hop| *hop != Hop::Silent);
        if let Some(last) = last {
            let silent = self.hops[..last].iter().filter(|hop| **hop == Hop::Silent).count();
            measure.sample("last_hop", Unit::Count, (last + 1) as f64);
            measure.sample("silent_hops", Unit::Count, silent as f64);
        }
        match (self.end, self.hops.last()) {
            (End::Reached, Some(Hop::Answered { took, .. })) => {
                measure.sample("hops", Unit::Count, self.hops.len() as f64);
                Ok(*took)
            }
            (End::Refused, _) => Err(Failure::new("a hop says that there is no way to the server")),
            (End::Far, _) => Err(Failure::new(format!("the server is farther than {MOST} hops"))),
            _ => Err(Failure::new("nobody answers any more before the server")),
        }
    }
}

/// All the walks to one server.
#[derive(Debug, Clone, Default)]
pub struct Seen {
    /// Each of them, in its order.
    pub walks: Vec<Walk>,
}

impl Seen {
    /// The address that answered most times at each hop, or the first of those that did. Nothing where nobody ever did.
    /// It ends with the last hop that answered.
    fn way(&self) -> Vec<Option<IpAddr>> {
        let longest = self.walks.iter().map(|walk| walk.hops.len()).max().unwrap_or(0);
        let mut way: Vec<Option<IpAddr>> = (0..longest)
            .map(|place| {
                let mut found: Vec<(IpAddr, usize)> = Vec::new();
                for from in self.walks.iter().filter_map(|walk| answered(walk, place)) {
                    match found.iter_mut().find(|(known, _)| *known == from.0) {
                        Some((_, times)) => *times += 1,
                        None => found.push((from.0, 1)),
                    }
                }
                // Of two that are as many, `max_by_key` gives the last one.
                found.into_iter().rev().max_by_key(|(_, times)| *times).map(|(from, _)| from)
            })
            .collect();
        way.truncate(way.iter().rposition(Option::is_some).map_or(0, |last| last + 1));
        way
    }

    /// How many walks had somebody else at some hop. A hop that was silent once is no other way.
    fn others(&self, way: &[Option<IpAddr>]) -> usize {
        let other = |walk: &&Walk| {
            way.iter().enumerate().any(|(place, usual)| {
                answered(walk, place).is_some_and(|(from, _)| usual.is_some_and(|usual| usual != from))
            })
        };
        self.walks.iter().filter(other).count()
    }
}

fn answered(walk: &Walk, place: usize) -> Option<(IpAddr, Duration)> {
    match walk.hops.get(place) {
        Some(Hop::Answered { from, took }) => Some((*from, *took)),
        _ => None,
    }
}

/// Works out what only all the walks together say: the fingerprint of the way, and how often it was another one.
pub fn finish(measure: &mut Measure, seen: &Seen, sealer: &Sealer) {
    let way = seen.way();
    if way.is_empty() {
        measure.labels.insert("route".to_owned(), "unknown".to_owned());
        return;
    }
    // The number of each hop goes along, so that a silent one in the middle is not the same as none.
    let hops = way.iter().enumerate().filter_map(|(place, from)| Some(format!("{}={}", place + 1, (*from)?)));
    let print = sealer.fingerprint(hops.collect::<Vec<_>>().join(" ").as_bytes());
    measure.labels.insert("route".to_owned(), print[..16].to_owned());
    let reached = seen.walks.iter().filter(|walk| walk.end == End::Reached).count();
    let words = match reached {
        0 => "no",
        all if all == seen.walks.len() => "yes",
        _ => "sometimes",
    };
    measure.labels.insert("reached".to_owned(), words.to_owned());
    measure.sample("other_way_ratio", Unit::Ratio, seen.others(&way) as f64 / seen.walks.len() as f64);
    if reached == 0 {
        measure.notes.push(format!("the last hop that answers is number {}, and it is not the server", way.len()));
    }
}

/// A line for each hop until the last one that answers, with the labels of the whole way.
pub fn hops(whole: &Measure, seen: &Seen, sealer: &Sealer) -> Vec<Measure> {
    let one = |(place, usual): (usize, &Option<IpAddr>)| {
        let mut line = Measure::new("net.hop");
        line.labels.clone_from(&whole.labels);
        line.labels.remove("reached");
        let (private, print) = match usual {
            Some(from) => (if is_private(*from) { "yes" } else { "no" }, short(sealer, *from)),
            None => ("unknown", "unknown".to_owned()),
        };
        line = line.label("hop", (place + 1).to_string()).label("private", private).label("address", print);
        for walk in seen.walks.iter().filter(|walk| walk.hops.len() > place) {
            match answered(walk, place) {
                Some((from, took)) if Some(from) == *usual => line.sample("hop_ms", Unit::Ms, ms(took)),
                Some(_) => line.failed("somebody else answered"),
                None => line.failed("no answer"),
            }
        }
        line
    };
    seen.way().iter().enumerate().map(one).collect()
}

/// The hops for whoever looks at the screen. Their addresses are only there if that person asked for them.
pub fn drawing(lines: &[Measure], seen: &Seen, addresses: bool) -> Vec<String> {
    let one = |(line, from): (&Measure, Option<IpAddr>)| {
        let hop = &line.labels["hop"];
        let samples = line.metrics.get("hop_ms").map(|series| series.samples.as_slice()).unwrap_or_default();
        let Some(middle) = median(samples) else { return format!("hop {hop:>2}  no answer") };
        let place = if line.labels["private"] == "yes" { "private" } else { "public" };
        let address = from.filter(|_| addresses).map_or(String::new(), |from| format!("  {from}"));
        format!("hop {hop:>2}  {:>9}  {place:<7}  {}{address}", say::time(middle), line.labels["address"])
    };
    lines.iter().zip(seen.way()).map(one).collect()
}

/// The fingerprint of one address. 48 bits are plenty for the hops of a way.
fn short(sealer: &Sealer, from: IpAddr) -> String {
    sealer.fingerprint(from.to_string().as_bytes())[..12].to_owned()
}

/// Whether an address is only of this computer, of its network, or of that of its provider.
fn is_private(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(four) => {
            let [first, second, ..] = four.octets();
            // 100.64.0.0/10 is for providers that share an address among many (RFC 6598).
            let shared = first == 100 && second & 0xc0 == 64;
            four.is_private() || four.is_loopback() || four.is_link_local() || shared
        }
        IpAddr::V6(six) => six.is_loopback() || six.is_unique_local() || six.is_unicast_link_local(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hop(address: &str, took: u64) -> Hop {
        Hop::Answered { from: address.parse().unwrap(), took: Duration::from_millis(took) }
    }

    fn walked(hops: &[Hop], end: End) -> Walk {
        Walk { hops: hops.to_vec(), end }
    }

    /// Everything that a probe prints of these walks.
    fn lines(walks: &[Walk], sealer: &Sealer) -> (Measure, Vec<Measure>, Seen) {
        let mut whole = Measure::new("net.route").label("host", "example.com");
        for walk in walks {
            match walk.record(&mut whole) {
                Ok(took) => whole.sample("rtt_ms", Unit::Ms, ms(took)),
                Err(failure) => whole.failed(failure.0),
            }
        }
        let seen = Seen { walks: walks.to_vec() };
        finish(&mut whole, &seen, sealer);
        let hops = hops(&whole, &seen, sealer);
        (whole, hops, seen)
    }

    const ROUTER: &str = "192.168.1.1";
    const FIRST: &str = "198.51.100.7";
    const OTHER: &str = "198.51.100.8";
    const SERVER: &str = "203.0.113.9";

    #[test]
    fn a_walk_ends_when_there_is_nothing_more_to_ask() {
        let mut walker = Walker::default();
        assert_eq!(walker.add(hop(ROUTER, 1), None), None);
        for _ in 1..QUIET {
            assert_eq!(walker.add(Hop::Silent, None), None);
        }
        let walk = walker.add(Hop::Silent, None).unwrap();
        assert_eq!((walk.hops.len(), walk.end), (1 + QUIET, End::Silent));
        let mut far = Walker::default();
        let ends: Vec<_> = (0..MOST).map(|_| far.add(hop(ROUTER, 1), None).map(|walk| walk.end)).collect();
        assert_eq!(ends[MOST - 1], Some(End::Far));
        assert!(ends[..MOST - 1].iter().all(Option::is_none));
        assert_eq!(Walker::default().add(hop(SERVER, 1), Some(End::Reached)).unwrap().end, End::Reached);
    }

    #[test]
    fn a_way_has_its_numbers_and_no_address() {
        let sealer = Sealer::new([7; 32]);
        let walk = walked(&[hop(ROUTER, 1), Hop::Silent, hop(FIRST, 8), hop(SERVER, 12)], End::Reached);
        let (whole, hops, seen) = lines(&[walk.clone(), walk], &sealer);
        for (metric, samples) in
            [("rtt_ms", [12.0; 2]), ("hops", [4.0; 2]), ("last_hop", [4.0; 2]), ("silent_hops", [1.0; 2])]
        {
            assert_eq!(whole.metrics[metric].samples, samples, "{metric}");
        }
        assert_eq!(whole.metrics["other_way_ratio"].samples, [0.0]);
        assert_eq!(whole.labels["reached"], "yes");
        let private: Vec<_> = hops.iter().map(|line| line.labels["private"].as_str()).collect();
        assert_eq!(private, ["yes", "unknown", "no", "no"]);
        assert_eq!(hops[2].metrics["hop_ms"].samples, [8.0, 8.0]);
        assert_eq!(hops[1].failures["no answer"], 2);

        let text = serde_json::to_string(&(&whole, &hops)).unwrap();
        let plain = drawing(&hops, &seen, false).join("\n");
        let asked = drawing(&hops, &seen, true).join("\n");
        for address in [ROUTER, FIRST, SERVER] {
            assert!(!text.contains(address) && !plain.contains(address), "{text}\n{plain}");
            assert!(asked.contains(address), "{asked}");
        }
        assert!(plain.contains("hop  2  no answer"), "{plain}");
    }

    #[test]
    fn two_ways_are_told_apart_and_the_same_one_is_the_same() {
        let sealer = Sealer::new([7; 32]);
        let print = |walks: &[Walk]| lines(walks, &sealer).0.labels["route"].clone();
        let one = walked(&[hop(ROUTER, 1), hop(FIRST, 8), hop(SERVER, 12)], End::Reached);
        let slower = walked(&[hop(ROUTER, 9), hop(FIRST, 80), hop(SERVER, 99)], End::Reached);
        let two = walked(&[hop(ROUTER, 1), hop(OTHER, 8), hop(SERVER, 12)], End::Reached);
        let shy = walked(&[hop(ROUTER, 1), Hop::Silent, hop(SERVER, 12)], End::Reached);
        assert_eq!(print(std::slice::from_ref(&one)), print(&[slower]));
        assert_ne!(print(std::slice::from_ref(&one)), print(std::slice::from_ref(&two)));
        // Who was silent once is known from the other times, and is no other way.
        let (whole, ..) = lines(&[shy, one.clone(), one.clone()], &sealer);
        assert_eq!(whole.labels["route"], print(std::slice::from_ref(&one)));
        assert_eq!(whole.metrics["other_way_ratio"].samples, [0.0]);
        // Of four, one went another way.
        let (whole, hops, _) = lines(&[one.clone(), two, one.clone(), one.clone()], &sealer);
        assert_eq!(whole.labels["route"], print(std::slice::from_ref(&one)));
        assert_eq!(whole.metrics["other_way_ratio"].samples, [0.25]);
        assert_eq!(hops[1].failures["somebody else answered"], 1);
        // Another lab has another key.
        assert_ne!(lines(std::slice::from_ref(&one), &Sealer::new([8; 32])).0.labels["route"], print(&[one]));
    }

    #[test]
    fn where_it_stops_is_said_and_is_no_distance_to_the_server() {
        let sealer = Sealer::new([7; 32]);
        let mut hops = vec![hop(ROUTER, 1), hop(FIRST, 8)];
        let refused = walked(&hops, End::Refused);
        hops.extend([Hop::Silent; QUIET]);
        let (whole, each, _) = lines(&[walked(&hops, End::Silent), refused], &sealer);
        assert_eq!(whole.labels["reached"], "no");
        assert_eq!(whole.metrics["last_hop"].samples, [2.0, 2.0]);
        assert!(!whole.metrics.contains_key("rtt_ms") && !whole.metrics.contains_key("hops"));
        assert_eq!((whole.failures.len(), each.len()), (2, 2));
        assert!(whole.notes[0].contains("number 2"), "{:?}", whole.notes);

        let (nothing, none, _) = lines(&[walked(&[Hop::Silent; QUIET], End::Silent)], &sealer);
        assert_eq!((nothing.labels["route"].as_str(), none.len()), ("unknown", 0));
        assert!(nothing.metrics.is_empty());
    }

    #[test]
    fn private_is_what_is_not_of_everybody() {
        for (address, private) in [
            ("10.0.0.1", true),
            ("100.64.0.1", true),
            ("100.128.0.1", false),
            ("127.0.0.1", true),
            ("169.254.1.1", true),
            ("172.32.0.1", false),
            ("::1", true),
            ("fd00::1", true),
            ("fe80::1", true),
            ("2001:db8::1", false),
        ] {
            assert_eq!(is_private(address.parse().unwrap()), private, "{address}");
        }
    }
}
