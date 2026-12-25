//! The formats of `/proc`, apart from where they come from.

use crate::sampler::Ticks;
use lab_core::event::Thermal;

/// `/proc/stat`: user, nice, system, idle, iowait, irq, softirq and steal of each processor.
pub(super) fn stat(text: &str) -> Vec<Ticks> {
    text.lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once(' ')?;
            name.strip_prefix("cpu")?.parse::<u32>().ok()?;
            let n: Vec<u64> = rest.split_whitespace().map_while(|n| n.parse().ok()).collect();
            let at = |place: usize| n.get(place).copied().unwrap_or(0);
            // Waiting for a disk is doing nothing. What the host took is not ours, but nobody else could use it.
            (n.len() >= 4).then(|| Ticks { busy: [at(0) + at(1), at(2) + at(5) + at(6), at(7)], idle: at(3) + at(4) })
        })
        .collect()
}

/// A list of numbers such as `0-3,8`.
pub(super) fn list(text: &str) -> Vec<usize> {
    text.trim()
        .split(',')
        .filter_map(|part| {
            let (first, last) = part.split_once('-').unwrap_or((part, part));
            let (first, last): (usize, usize) = (first.parse().ok()?, last.parse().ok()?);
            (last < 4096).then_some(first..=last)
        })
        .flatten()
        .collect()
}

/// One line of `/proc/meminfo`, in bytes.
pub(super) fn meminfo(text: &str, name: &str) -> Option<u64> {
    let line = text.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))?;
    line.split_whitespace().next()?.parse::<u64>().ok().map(|kib| kib * 1024)
}

/// One line with a name and a number.
pub(super) fn field(text: &str, name: &str) -> Option<u64> {
    text.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix([' ', ':'])?.trim().parse().ok())
}

/// How much of the last ten seconds some waited, and all did, in percent.
pub(super) fn pressure(text: &str) -> Option<(f64, f64)> {
    let of = |kind: &str| -> Option<f64> {
        let line = text.lines().find(|line| line.starts_with(kind))?;
        line.split_whitespace().find_map(|word| word.strip_prefix("avg10="))?.parse().ok()
    };
    Some((of("some")?, of("full").unwrap_or(0.0)))
}

/// What was read and written, in bytes, of the disks that are `real`. A sector there has always 512.
pub(super) fn diskstats(text: &str, real: impl Fn(&str) -> bool) -> Option<(u64, u64)> {
    text.lines()
        .filter_map(|line| {
            let words: Vec<_> = line.split_whitespace().collect();
            real(words.get(2)?).then_some(())?;
            Some((words.get(5)?.parse::<u64>().ok()? * 512, words.get(9)?.parse::<u64>().ok()? * 512))
        })
        .fold(None, |sum, (read, written)| {
            let (all_read, all_written) = sum.unwrap_or((0, 0));
            Some((all_read + read, all_written + written))
        })
}

/// What a temperature means for a zone with these points. Nothing if the zone does not slow anything down.
pub(super) fn thermal(now: i64, points: &[(String, i64)]) -> Option<Thermal> {
    let mut level = None;
    for (kind, at) in points {
        let meaning = match kind.as_str() {
            "passive" => Thermal::Fair,
            "hot" => Thermal::Serious,
            "critical" => Thermal::Critical,
            _ => continue,
        };
        if *at <= 0 {
            continue;
        }
        level = level.max(Some(if now >= *at { meaning } else { Thermal::Nominal }));
    }
    level
}

/// The interfaces of the ways to everywhere in `/proc/net/route`, the one with the lowest metric first.
pub(super) fn default_routes(text: &str) -> Vec<String> {
    let mut all: Vec<_> = text
        .lines()
        .skip(1)
        .filter_map(|line| {
            let words: Vec<_> = line.split_whitespace().collect();
            let everywhere = *words.get(1)? == "00000000" && *words.get(7)? == "00000000";
            if everywhere { Some((words.get(6)?.parse::<u64>().ok()?, words[0].to_owned())) } else { None }
        })
        .collect();
    all.sort();
    all.into_iter().map(|(_, name)| name).collect()
}

/// What `/proc/PID/stat` says that we use.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Stat {
    pub name: String,
    pub state: char,
    pub parent: u32,
    pub group: u32,
    pub faults: u64,
    pub waited_faults: u64,
    pub ticks: u64,
    pub waited_ticks: u64,
    pub start: u64,
    pub rss_pages: u64,
}

/// The name of a program can have spaces and parentheses, so what comes after it begins at the last one.
pub(super) fn process(text: &str) -> Option<Stat> {
    let (before, after) = text.rsplit_once(')')?;
    let name = before.split_once('(')?.1.to_owned();
    let words: Vec<_> = after.split_whitespace().collect();
    let n = |at: usize| words.get(at)?.parse::<u64>().ok();
    Some(Stat {
        name,
        state: words.first()?.chars().next()?,
        parent: u32::try_from(n(1)?).ok()?,
        group: u32::try_from(n(2)?).ok()?,
        faults: n(7)? + n(9)?,
        waited_faults: n(8)? + n(10)?,
        ticks: n(11)? + n(12)?,
        waited_ticks: n(13)? + n(14)?,
        start: n(19)?,
        rss_pages: n(21)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processors_without_the_line_of_all_of_them() {
        let all = stat("cpu  10 0 10 10\ncpu0 1 2 3 4 5 6 7 8 0 0\ncpu1 1 1 1 1\nintr 5\ncpu2 1\ncpufreq 1 2 3 4\n");
        assert_eq!(all, [Ticks { busy: [3, 16, 8], idle: 9 }, Ticks { busy: [2, 1, 0], idle: 1 }]);
    }

    #[test]
    fn lists_of_processors() {
        assert_eq!(list("0-2,5\n"), [0, 1, 2, 5]);
        assert_eq!(list(""), [0; 0]);
        assert_eq!(list("0-99999999999"), [0; 0]);
        assert_eq!(list("x,3"), [3]);
    }

    #[test]
    fn memory_and_pressure() {
        let info = "MemTotal:       100 kB\nMemTotalX: 7 kB\nMemAvailable:    40 kB\n";
        assert_eq!(meminfo(info, "MemTotal"), Some(102_400));
        assert_eq!(meminfo(info, "SwapFree"), None);
        let text = "some avg10=12.50 avg60=0.00 avg300=0.00 total=9\nfull avg10=1.00 avg60=0.00 avg300=0.00 total=0";
        assert_eq!(pressure(text), Some((12.5, 1.0)));
        // As `/proc/pressure/io` was while a disk had too much to do, and one of an older kernel, without `full`.
        let io = "some avg10=97.31 avg60=61.04 avg300=17.90 total=81530871\nfull avg10=88.02 avg60=55.50 avg300=16.02 total=1";
        assert_eq!(pressure(io), Some((97.31, 88.02)));
        assert_eq!(pressure("some avg10=0.18 avg60=0.10 avg300=0.02 total=5"), Some((0.18, 0.0)));
        assert_eq!(pressure("some"), None);
        assert_eq!(field("file 3\ninactive_file 7\n", "inactive_file"), Some(7));
    }

    #[test]
    fn only_real_disks_and_not_their_parts() {
        let text =
            "   8 0 sda 10 0 100 5 20 0 200 5 0 0 0\n   8 1 sda1 10 0 100 5 20 0 200 5 0 0 0\n 7 0 loop0 1 0 1 1\n";
        assert_eq!(diskstats(text, |name| name == "sda"), Some((51_200, 102_400)));
        assert_eq!(diskstats(text, |_| false), None);
    }

    #[test]
    fn heat_by_the_points_of_the_zone() {
        let points = [("active".to_owned(), 10), ("passive".to_owned(), 80_000), ("critical".to_owned(), 100_000)];
        assert_eq!(thermal(50_000, &points), Some(Thermal::Nominal));
        assert_eq!(thermal(85_000, &points), Some(Thermal::Fair));
        assert_eq!(thermal(101_000, &points), Some(Thermal::Critical));
        assert_eq!(thermal(101_000, &points[..1]), None);
        assert_eq!(thermal(50, &[("critical".to_owned(), 0)]), None);
    }

    #[test]
    fn the_way_out_is_the_cheapest_one() {
        let text = "Iface Destination Gateway Flags RefCnt Use Metric Mask MTU Window IRTT\n\
                    eth0 00000000 0101A8C0 0003 0 0 100 00000000 0 0 0\n\
                    wlan0 00000000 0101A8C0 0003 0 0 50 00000000 0 0 0\n\
                    br0 0000A8C0 00000000 0001 0 0 0 00FFFFFF 0 0 0\n";
        assert_eq!(default_routes(text), ["wlan0", "eth0"]);
        assert!(default_routes("").is_empty());
    }

    #[test]
    fn a_name_can_have_anything() {
        let line =
            "42 (a) b (c) S 7 42 42 0 -1 4194560 100 200 3 4 11 12 13 14 20 0 1 0 5555 1000 33 18446744073709551615";
        let one = process(line).unwrap();
        assert_eq!((one.name.as_str(), one.state, one.parent, one.group), ("a) b (c", 'S', 7, 42));
        assert_eq!((one.faults, one.waited_faults, one.ticks, one.waited_ticks), (103, 204, 23, 27));
        assert_eq!((one.start, one.rss_pages), (5555, 33));
        assert!(process("42 (x) S 1").is_none());
        assert!(process("").is_none());
    }
}
