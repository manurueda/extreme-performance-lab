//! From which size on it is worth it to search on the graphics processor.
//!
//! What a tool next to Claude Code could move there is work over many bytes, such as searching. The graphics processor
//! is faster once it runs, and it takes a while until it begins, so there is a size below which it is only a loss.
//! Everybody counts the same matches in the same text: one thread, all the threads, and Metal.

use super::{median, threads};
use anyhow::{Result, bail};
use clap::Args;
use lab_core::measure::{Measure, Unit};
use std::collections::BTreeMap;
use std::time::Instant;

/// How to ask it.
#[derive(Debug, Args)]
pub struct Options {
    /// The smallest text, in KiB.
    #[arg(long, default_value_t = 64, value_parser = clap::value_parser!(u64).range(1..=1_048_576))]
    from_kib: u64,
    /// The largest text, in KiB. Each one is four times the one before.
    #[arg(long, default_value_t = 262_144, value_parser = clap::value_parser!(u64).range(1..=1_048_576))]
    to_kib: u64,
    /// How many times with each size.
    #[arg(long, default_value_t = 9, value_parser = clap::value_parser!(u32).range(1..=1000))]
    repeat: u32,
}

/// What we look for. It is a name such as those of a program, and nothing else in the text has a capital letter.
const NEEDLE: &[u8] = b"parseRequestBody";

/// Who searches.
const WAYS: [&str; 4] = ["cpu-one", "cpu-all", "gpu", "gpu-with-copy"];

/// A text of small letters without any order, with what we look for now and then, and how many times it is there: also
/// at the very beginning and at the very end.
fn text(bytes: usize) -> (Vec<u8>, u64) {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut text: Vec<u8> = (0..bytes)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            b'a' + (seed % 26) as u8
        })
        .collect();
    let last = bytes.saturating_sub(NEEDLE.len());
    // An odd distance, so that it is at every place inside of the blocks of the others.
    let places: std::collections::BTreeSet<usize> =
        (0..last.saturating_sub(NEEDLE.len())).step_by(4099).chain([last]).collect();
    if bytes < NEEDLE.len() {
        return (text, 0);
    }
    for at in &places {
        text[*at..*at + NEEDLE.len()].copy_from_slice(NEEDLE);
    }
    (text, places.len() as u64)
}

/// Every place where it begins, also when two of them overlap.
fn count(text: &[u8], needle: &[u8]) -> u64 {
    let finder = memchr::memmem::Finder::new(needle);
    let (mut from, mut found) = (0, 0);
    while let Some(at) = text.get(from..).and_then(|rest| finder.find(rest)) {
        found += 1;
        from += at + 1;
    }
    found
}

/// The same with several threads. Each one looks a little into the part of the next one, for what is on the border.
fn count_together(text: &[u8], needle: &[u8], threads: usize) -> u64 {
    let part = text.len().div_ceil(threads.max(1)).max(1);
    std::thread::scope(|scope| {
        let all: Vec<_> = (0..text.len())
            .step_by(part)
            .map(|start| {
                let end = (start + part + needle.len().saturating_sub(1)).min(text.len());
                scope.spawn(move || count(&text[start..end], needle))
            })
            .collect();
        all.into_iter().map(|thread| thread.join().unwrap_or(0)).sum()
    })
}

pub(super) fn run(options: &Options) -> Result<bool> {
    let gpu = match metal::Searcher::new() {
        Ok(gpu) => gpu,
        Err(why) => bail!("no comparison: {why}"),
    };
    let sizes: Vec<u64> = std::iter::successors(Some(options.from_kib), |size| size.checked_mul(4))
        .take_while(|size| *size <= options.to_kib)
        .collect();
    if sizes.is_empty() {
        bail!("the largest text is smaller than the smallest one");
    }
    let mut right = true;
    let mut medians: Vec<(u64, BTreeMap<&str, f64>)> = Vec::new();
    for kib in sizes {
        let bytes = kib * 1024;
        let (text, expected) = text(usize::try_from(bytes)?);
        let kept = gpu.keep(&text).map_err(anyhow::Error::msg)?;
        let mut all: BTreeMap<&str, Measure> = WAYS
            .iter()
            .map(|way| (*way, Measure::new("host.gpu").label("way", *way).label("bytes", bytes.to_string())))
            .collect();
        // One round that does not count: the first time everything has to wake up.
        for round in 0..=options.repeat as usize {
            for turn in 0..WAYS.len() {
                let way = WAYS[(round + turn) % WAYS.len()];
                let began = Instant::now();
                let found = match way {
                    "cpu-one" => Ok(count(&text, NEEDLE)),
                    "cpu-all" => Ok(count_together(&text, NEEDLE, threads())),
                    "gpu" => gpu.count(&kept, NEEDLE),
                    _ => gpu.keep(&text).and_then(|kept| gpu.count(&kept, NEEDLE)),
                };
                let took = began.elapsed();
                let Some(measure) = all.get_mut(way) else { continue };
                match found {
                    Ok(found) if found != expected => {
                        right = false;
                        measure.failed(format!("found {found} and there are {expected}"));
                    }
                    Err(why) => {
                        right = false;
                        measure.failed(why);
                    }
                    Ok(_) if round > 0 => {
                        measure.sample("wall_ms", Unit::Ms, crate::child::ms(took));
                        measure.sample(
                            "searched_bytes_per_s",
                            Unit::BytesPerSecond,
                            bytes as f64 / took.as_secs_f64().max(1e-9),
                        );
                    }
                    Ok(_) => {}
                }
            }
        }
        let mut middle = BTreeMap::new();
        for (way, measure) in &all {
            measure.print()?;
            if let Some(ms) = measure.metrics.get("wall_ms").and_then(|series| median(&series.samples)) {
                middle.insert(*way, ms);
            }
        }
        medians.push((bytes, middle));
    }
    for way in ["gpu", "gpu-with-copy"] {
        let mut answer = Measure::new("host.gpu.worth").label("way", way).label("device", gpu.name());
        match worth_from(&medians, way) {
            Some(bytes) => answer.sample("worth_from_bytes", Unit::Bytes, bytes as f64),
            None => answer.notes.push("The processors were faster with the largest text of this probe".into()),
        }
        answer.notes.push("Against the faster of one thread and all of them, by the median, from that size on".into());
        answer.print()?;
    }
    Ok(right)
}

/// The size from which `way` beats the processors, there and with every larger one.
fn worth_from(medians: &[(u64, BTreeMap<&str, f64>)], way: &str) -> Option<u64> {
    let wins = |all: &BTreeMap<&str, f64>| -> Option<bool> {
        let cpu = all.get("cpu-one")?.min(*all.get("cpu-all")?);
        Some(*all.get(way)? < cpu)
    };
    medians.iter().rev().take_while(|(_, all)| wins(all) == Some(true)).last().map(|(bytes, _)| *bytes)
}

/// The graphics processor of a Mac.
#[cfg(target_os = "macos")]
#[path = "../mac/metal.rs"]
mod metal;

/// Metal is only on a Mac.
#[cfg(not(target_os = "macos"))]
mod metal {
    pub(super) enum Searcher {}

    pub(super) struct Kept;

    impl Searcher {
        pub(super) fn new() -> Result<Self, String> {
            Err("Metal is only on a Mac".to_owned())
        }

        pub(super) fn name(&self) -> String {
            match *self {}
        }

        pub(super) fn keep(&self, _: &[u8]) -> Result<Kept, String> {
            match *self {}
        }

        pub(super) fn count(&self, _: &Kept, _: &[u8]) -> Result<u64, String> {
            match *self {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slowly(text: &[u8], needle: &[u8]) -> u64 {
        text.windows(needle.len()).filter(|part| *part == needle).count() as u64
    }

    #[test]
    fn everybody_finds_the_same() {
        for bytes in [0, 5, NEEDLE.len(), 40, 4096, 100_003] {
            let (text, expected) = text(bytes);
            assert_eq!(slowly(&text, NEEDLE), expected, "{bytes}");
            assert_eq!(count(&text, NEEDLE), expected, "{bytes}");
            for threads in [1, 2, 7, 64] {
                assert_eq!(count_together(&text, NEEDLE, threads), expected, "{bytes} {threads}");
            }
        }
        // Those that overlap count too, and those on a border only once.
        let same = [b'a'; 1000];
        assert_eq!((count(&same, b"aaa"), count_together(&same, b"aaa", 13)), (998, 998));
    }

    #[test]
    fn worth_it_only_from_where_it_always_is() {
        let one = |bytes, cpu, gpu| (bytes, BTreeMap::from([("cpu-one", cpu), ("cpu-all", cpu * 2.0), ("gpu", gpu)]));
        assert_eq!(worth_from(&[one(1, 1.0, 9.0), one(4, 4.0, 3.0), one(16, 16.0, 5.0)], "gpu"), Some(4));
        assert_eq!(worth_from(&[one(1, 9.0, 1.0), one(4, 4.0, 5.0), one(16, 16.0, 5.0)], "gpu"), Some(16));
        assert_eq!(worth_from(&[one(1, 9.0, 1.0), one(4, 4.0, 5.0)], "gpu"), None);
        assert_eq!(worth_from(&[one(1, 9.0, 1.0)], "gpu-with-copy"), None);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn the_graphics_processor_finds_the_same() {
        let gpu = match metal::Searcher::new() {
            Ok(gpu) => gpu,
            Err(why) => return eprintln!("skipped: {why}"),
        };
        for bytes in [0, 5, NEEDLE.len(), 255, 256, 257, 4096, 1_000_003] {
            let (text, expected) = text(bytes);
            let kept = gpu.keep(&text).unwrap();
            assert_eq!(gpu.count(&kept, NEEDLE).unwrap(), expected, "{bytes}");
        }
        let kept = gpu.keep(&[b'a'; 1000]).unwrap();
        assert_eq!(gpu.count(&kept, b"aaa").unwrap(), 998);
        assert!(gpu.count(&kept, b"").is_err());
    }
}
