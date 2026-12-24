//! How the `traceroute` of a Mac is asked, and what it says.

use super::{End, Hop};
use std::net::IpAddr;
use std::time::Duration;

/// What it is asked, before the address. Nothing in here comes from anybody but the name of an interface that is there:
/// numbers and no names, echoes, one packet for each hop, two seconds for each, and no more hops than we want.
pub fn arguments(interface: Option<&str>) -> Vec<String> {
    let most = super::MOST.to_string();
    let mut all: Vec<String> = ["-n", "-I", "-q", "1", "-w", "2", "-m", &most].map(str::to_owned).to_vec();
    if let Some(name) = interface {
        all.extend(["-i".to_owned(), name.to_owned()]);
    }
    all
}

/// One line of its answer: the number of the hop, what came back, and whether it is the last one. Nothing if it is of
/// something else.
pub fn line(text: &str, server: IpAddr) -> Option<(usize, Hop, Option<End>)> {
    let mut words = text.split_whitespace();
    let number = words.next()?.parse().ok()?;
    let who = words.next()?;
    if who == "*" {
        return Some((number, Hop::Silent, None));
    }
    // An address of only one network has the interface behind.
    let from: IpAddr = who.split('%').next()?.parse().ok()?;
    let took: f64 = words.next()?.parse().ok()?;
    if words.next() != Some("ms") || !(0.0..=60_000.0).contains(&took) {
        return None;
    }
    let hop = Hop::Answered { from, took: Duration::from_secs_f64(took / 1000.0) };
    // `!H`, `!N`, `!X` and others say why there is no way. A `!` alone only says something of the answer.
    let refused = words.any(|word| word.len() > 1 && word.starts_with('!'));
    let end = if refused { Some(End::Refused) } else { (from == server).then_some(End::Reached) };
    Some((number, hop, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, server: &str) -> Vec<(usize, Hop, Option<End>)> {
        text.lines().filter_map(|one| line(one, server.parse().unwrap())).collect()
    }

    fn hop(address: &str, micros: u64) -> Hop {
        Hop::Answered { from: address.parse().unwrap(), took: Duration::from_micros(micros) }
    }

    #[test]
    fn what_a_mac_says_is_read() {
        let four = "traceroute to 203.0.113.9 (203.0.113.9), 30 hops max, 48 byte packets\n \
                    1  192.168.1.1  3.125 ms\n 2  *\n 3  198.51.100.7  8.500 ms\n10  203.0.113.9  12.250 ms\n";
        assert_eq!(
            read(four, "203.0.113.9"),
            [
                (1, hop("192.168.1.1", 3125), None),
                (2, Hop::Silent, None),
                (3, hop("198.51.100.7", 8500), None),
                (10, hop("203.0.113.9", 12_250), Some(End::Reached)),
            ]
        );
        let six = "traceroute6 to 2001:db8::9 (2001:db8::9) from 2001:db8:1::2, 30 hops max, 16 byte packets\n \
                   1  fe80::1%en0  2.000 ms\n 2  2001:db8::9  9.000 ms\n";
        assert_eq!(
            read(six, "2001:db8::9"),
            [(1, hop("fe80::1", 2000), None), (2, hop("2001:db8::9", 9000), Some(End::Reached))]
        );
        assert_eq!(
            read(" 1  192.168.1.1  3.000 ms !H\n 2  198.51.100.7  4.000 ms !\n", "203.0.113.9"),
            [(1, hop("192.168.1.1", 3000), Some(End::Refused)), (2, hop("198.51.100.7", 4000), None)]
        );
    }

    #[test]
    fn a_damaged_answer_is_no_hop() {
        for damaged in [
            "",
            "1",
            "one  192.168.1.1  3.000 ms",
            " 1  router.example  3.000 ms",
            " 1  192.168.1.1",
            " 1  192.168.1.1  NaN ms",
            " 1  192.168.1.1  -1.0 ms",
            " 1  192.168.1.1  1e300 ms",
            " 1  192.168.1.1  3.000 s",
            "-1  192.168.1.1  3.000 ms",
        ] {
            assert_eq!(read(damaged, "203.0.113.9"), [], "{damaged:?}");
        }
    }

    #[test]
    fn only_the_interface_changes_what_is_asked() {
        assert_eq!(arguments(None).join(" "), "-n -I -q 1 -w 2 -m 30");
        assert_eq!(arguments(Some("en0")).join(" "), "-n -I -q 1 -w 2 -m 30 -i en0");
    }
}
