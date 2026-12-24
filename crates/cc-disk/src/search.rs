//! What the programs that index files do when many files appear. We only look: nothing of them is changed.

use crate::run::run;
use crate::scratch::Scratch;
use crate::stop;
use crate::units::{Dice, ms};
use crate::volume::Volume;
use anyhow::Context as _;
use lab_core::measure::{Measure, Unit};
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// Those of a Mac, and those that some Linux desktops have.
const INDEXERS: &[&str] = &[
    "mds",
    "mds_stores",
    "mdworker",
    "mdworker_shared",
    "mdbulkimport",
    "corespotlightd",
    "spotlightknowledged",
    "tracker-miner-f",
    "tracker-extract",
    "localsearch-3",
    "baloo_file",
    "baloo_file_extr",
];

/// What to do.
#[derive(Debug, Clone)]
pub struct Options {
    /// How many files to make.
    pub files: u32,
    /// How large each one is.
    pub size: u64,
    /// For how long to look after making them, and before.
    pub watch: Duration,
    /// What to call the volume.
    pub name: Option<String>,
}

/// How long we wait for a small program.
const LIMIT: Duration = Duration::from_secs(20);

/// The time of the processor that each indexer has had until now.
fn indexers() -> anyhow::Result<Times> {
    let ended = run(Command::new("ps").args(["-A", "-o", "pid=,time=,comm="]).env("LC_ALL", "C"), LIMIT)?;
    Ok(from_ps(&ended.good("ps")?.text()))
}

fn from_ps(text: &str) -> Times {
    let one = |line: &str| {
        let (pid, rest) = line.trim_start().split_once(char::is_whitespace)?;
        let (time, name) = rest.trim_start().split_once(char::is_whitespace)?;
        let name = name.trim().rsplit('/').next()?;
        INDEXERS.contains(&name).then_some(())?;
        Some((pid.parse().ok()?, cpu_time(time)?))
    };
    text.lines().filter_map(one).collect()
}

/// `1:02.50`, `00:01:02` or `2-03:04:05`.
fn cpu_time(text: &str) -> Option<Duration> {
    let (days, rest) = text.split_once('-').unwrap_or(("0", text));
    let mut seconds = 0.0;
    for part in rest.split(':') {
        let part: f64 = part.parse().ok()?;
        seconds = seconds * 60.0 + part;
    }
    seconds += days.parse::<f64>().ok()? * 86_400.0;
    (0.0..1e10).contains(&seconds).then(|| Duration::from_secs_f64(seconds))
}

/// Adds up what each program had since the last time. One that ended in between takes its last bit with it.
fn since(before: &Times, now: &Times) -> Duration {
    now.iter().map(|(pid, time)| time.saturating_sub(before.get(pid).copied().unwrap_or_default())).sum()
}

/// The time of the processor that each program has had, by its number.
type Times = HashMap<u32, Duration>;

/// What the indexers do for a while, look by look, and what they had at the end.
fn look(time: Duration, mut last: Times) -> anyhow::Result<(Vec<(Duration, Duration)>, Times)> {
    let start = Instant::now();
    let mut looks = Vec::new();
    while start.elapsed() < time && !stop::asked() {
        stop::wait(Duration::from_millis(500).min(time));
        let now = indexers()?;
        looks.push((start.elapsed(), since(&last, &now)));
        last = now;
    }
    Ok((looks, last))
}

/// Makes many files, and looks at what the indexers do before, during and after.
pub fn probe(folder: &Path, options: &Options) -> anyhow::Result<(Vec<Measure>, bool)> {
    anyhow::ensure!((1..=1_000_000).contains(&options.files), "from one to a million files");
    let volume = Volume::of(folder)?;
    volume.check_room(u64::from(options.files) * options.size.next_multiple_of(4096))?;
    let mut measure = volume
        .measure("disk.search", options.name.as_deref())
        .label("files", options.files.to_string())
        .label("indexing", indexing(folder));

    let running = indexers()?;
    if running.is_empty() {
        measure.notes.push("none of the programs that we know as indexers runs here".to_owned());
    }
    let (quiet, before) = look(options.watch, running)?;
    let quiet: Duration = quiet.iter().map(|(_, busy)| *busy).sum();

    // Not a hidden one: those are not indexed, and then there would be nothing to see.
    let scratch = Scratch::new(folder, false).with_context(|| format!("writing in {}", folder.display()))?;
    let start = Instant::now();
    fill(scratch.path(), options)?;
    let making = start.elapsed();
    let during = indexers()?;
    let while_making = since(&before, &during);
    let (looks, _) = look(options.watch, during)?;

    measure.sample("create_ms", Unit::Ms, ms(making));
    measure.sample("indexer_before_ms", Unit::Ms, ms(quiet));
    measure.sample("indexer_during_ms", Unit::Ms, ms(while_making));
    measure.sample("indexer_after_ms", Unit::Ms, ms(looks.iter().map(|(_, busy)| *busy).sum()));
    // The last look in which they did more than one part in fifty of a processor.
    let last =
        looks.iter().rev().find(|(_, busy)| *busy > Duration::from_millis(10)).map_or(Duration::ZERO, |one| one.0);
    measure.sample("settle_ms", Unit::Ms, ms(last));
    if last >= options.watch.saturating_sub(Duration::from_secs(1)) && !options.watch.is_zero() {
        measure.notes.push("they were still busy when we stopped looking".to_owned());
    }
    if cfg!(target_os = "macos") && !stop::asked() {
        match found(scratch.path()) {
            Ok(found) => measure.sample("indexed_files", Unit::Count, found),
            Err(problem) => measure.notes.push(format!("mdfind does not say how many it knows: {problem:#}")),
        }
    }
    measure.notes.push("all that the indexers did is counted, also for files of others".to_owned());
    if stop::asked() {
        measure.notes.push("somebody stopped it before the end".to_owned());
    }
    Ok((vec![measure], stop::asked()))
}

/// Files of text, a hundred in each folder, with other words in each one.
fn fill(folder: &Path, options: &Options) -> anyhow::Result<()> {
    for number in 0..options.files {
        anyhow::ensure!(!stop::asked(), "stopped while making the files");
        let inside = folder.join(format!("d{}", number / 100));
        if number % 100 == 0 {
            std::fs::create_dir(&inside)?;
        }
        let mut dice = Dice::new(u64::from(number));
        let mut text = String::with_capacity(options.size as usize + 16);
        while (text.len() as u64) < options.size {
            text.push_str(&format!("word{:04} ", dice.below(10_000)));
        }
        std::fs::write(inside.join(format!("f{number}.txt")), text)?;
    }
    Ok(())
}

/// Whether Spotlight indexes the volume, as `mdutil` says. Of a folder inside it says that it does not know.
#[cfg(target_os = "macos")]
fn indexing(folder: &Path) -> &'static str {
    let Some(volume) = crate::volume::beginning(folder) else { return "unknown" };
    match run(Command::new("/usr/bin/mdutil").arg("-s").arg(volume), LIMIT) {
        Ok(ended) if ended.text().contains("Indexing enabled") => "on",
        Ok(ended) if ended.text().contains("ndexing disabled") => "off",
        _ => "unknown",
    }
}

/// Here there is nobody to ask.
#[cfg(not(target_os = "macos"))]
fn indexing(_: &Path) -> &'static str {
    "unknown"
}

fn found(folder: &Path) -> anyhow::Result<f64> {
    let mut command = Command::new("/usr/bin/mdfind");
    command.arg("-onlyin").arg(folder).args(["-count", "kMDItemFSName == '*.txt'"]);
    Ok(run(&mut command, LIMIT)?.good("mdfind")?.text().parse()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_read_as_each_system_writes_them() {
        assert_eq!(cpu_time("1:02.50"), Some(Duration::from_millis(62_500)));
        assert_eq!(cpu_time("00:01:02"), Some(Duration::from_secs(62)));
        assert_eq!(cpu_time("2-03:04:05"), Some(Duration::from_secs(183_845)));
        for wrong in ["", "-", "a:b", "-1:00", "inf"] {
            assert_eq!(cpu_time(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn only_indexers_count_and_only_what_is_new() {
        let before = from_ps("  310   1:00.00 /System/Library/Frameworks/Support/mds\n 9 9:00.00 /usr/bin/vim mds\n");
        assert_eq!(before, [(310, Duration::from_secs(60))].into());
        let now = from_ps("310 1:01.50 /System/Library/mds\n401 0:00.25 /a b/mdworker_shared\nrubbish\n");
        assert_eq!(since(&before, &now), Duration::from_millis(1750));
        assert_eq!(since(&now, &before), Duration::ZERO);
    }

    #[test]
    fn the_system_can_be_asked() {
        assert!(indexers().is_ok());
    }
}
