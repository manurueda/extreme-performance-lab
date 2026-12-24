//! Reading and writing: in order and not, in blocks of several sizes, by one or by many at once.

use crate::scratch::Scratch;
use crate::stop;
use crate::units::{Dice, ms, percentile};
use crate::volume::Volume;
use anyhow::Context as _;
use lab_core::measure::{Measure, Unit};
use std::fs::{File, OpenOptions};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::Path;
use std::time::{Duration, Instant};

/// How a program goes through a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    /// Reads one block after another.
    ReadInOrder,
    /// Reads blocks here and there.
    ReadAnywhere,
    /// Writes one block after another.
    WriteInOrder,
    /// Writes blocks here and there.
    WriteAnywhere,
    /// Writes a block, and waits until the system has given it to the disk (`fsync`).
    WriteAndSync,
    /// Writes a block, and waits until the disk itself says that it will not be lost (`F_FULLFSYNC`). Only a Mac tells
    /// this one from the one before.
    WriteForGood,
}

impl Pattern {
    /// All that this system knows.
    pub const ALL: &[Self] = &[
        Self::ReadInOrder,
        Self::ReadAnywhere,
        Self::WriteInOrder,
        Self::WriteAnywhere,
        Self::WriteAndSync,
        #[cfg(target_os = "macos")]
        Self::WriteForGood,
    ];

    /// What to write in the labels: what it does, in which order, and what it waits for.
    fn labels(self) -> [&'static str; 3] {
        match self {
            Self::ReadInOrder => ["read", "sequential", "none"],
            Self::ReadAnywhere => ["read", "random", "none"],
            Self::WriteInOrder => ["write", "sequential", "none"],
            Self::WriteAnywhere => ["write", "random", "none"],
            Self::WriteAndSync => ["write", "random", "fsync"],
            Self::WriteForGood => ["write", "random", "full_fsync"],
        }
    }

    fn reads(self) -> bool {
        matches!(self, Self::ReadInOrder | Self::ReadAnywhere)
    }

    fn in_order(self) -> bool {
        matches!(self, Self::ReadInOrder | Self::WriteInOrder)
    }

    fn waits(self) -> bool {
        matches!(self, Self::WriteAndSync | Self::WriteForGood)
    }
}

/// What to measure.
#[derive(Debug, Clone)]
pub struct Options {
    /// How large the file is.
    pub size: u64,
    /// The sizes of the blocks. Each one is a multiple of 4 KiB.
    pub blocks: Vec<u64>,
    /// How many do it at once.
    pub depths: Vec<u32>,
    /// For how long each one is measured in each round.
    pub time: Duration,
    /// How many rounds.
    pub rounds: u32,
    /// What the order of each round is drawn from.
    pub seed: u64,
    /// What to call the volume.
    pub name: Option<String>,
}

/// How many times we keep for each measure. The percentiles are of all.
const KEPT: usize = 1000;
/// What the memory of a block is a multiple of, which is what the disks that go around the cache want.
const ALIGNMENT: usize = 4096;

/// How the cache of the system is kept out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cache {
    /// `O_DIRECT`: it does not take part.
    #[cfg_attr(target_os = "macos", expect(dead_code, reason = "a Mac has no O_DIRECT"))]
    Direct,
    /// `F_NOCACHE`: the system is asked not to keep anything, and does not say whether it had it already.
    #[cfg_attr(not(target_os = "macos"), expect(dead_code, reason = "only a Mac has F_NOCACHE"))]
    Avoided,
    /// It takes part.
    Used,
}

impl Cache {
    fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Avoided => "nocache",
            Self::Used => "used",
        }
    }
}

struct Arm {
    pattern: Pattern,
    block: u64,
    depth: u32,
    times: Vec<f64>,
    busy: Duration,
    bytes_each_round: Vec<(f64, f64)>,
    measure: Measure,
}

/// Measures the volume where this folder is, and says whether somebody stopped it. It writes one file, and removes it.
pub fn probe(folder: &Path, options: &Options) -> anyhow::Result<(Vec<Measure>, bool)> {
    check(options)?;
    let volume = Volume::of(folder)?;
    volume.check_room(options.size)?;
    let scratch = Scratch::new(folder, true).with_context(|| format!("writing in {}", folder.display()))?;
    let path = scratch.path().join("file");
    let (file, cache) = make(&path, options.size)?;

    let mut arms = Vec::new();
    for pattern in Pattern::ALL {
        for block in &options.blocks {
            for depth in &options.depths {
                // To wait for the disk is about how long it takes, and larger blocks only blur it.
                if pattern.waits() && Some(block) != options.blocks.iter().min() {
                    continue;
                }
                let [does, order, sync] = pattern.labels();
                let measure = volume
                    .measure("disk.io", options.name.as_deref())
                    .label("does", does)
                    .label("order", order)
                    .label("sync", sync)
                    .label("block", block.to_string())
                    .label("depth", depth.to_string())
                    .label("cache", cache.as_str());
                let (times, bytes_each_round) = (Vec::new(), Vec::new());
                let (pattern, block, depth) = (*pattern, *block, *depth);
                arms.push(Arm { pattern, block, depth, times, busy: Duration::ZERO, bytes_each_round, measure });
            }
        }
    }
    let mut dice = Dice::new(options.seed);
    let mut order: Vec<usize> = (0..arms.len()).collect();
    for _ in 0..options.rounds {
        dice.shuffle(&mut order);
        for at in &order {
            if stop::asked() {
                break;
            }
            // What the one before left to be written is not for this one to pay.
            file.sync_all().context("writing what is waiting")?;
            once(&file, &mut arms[*at], options, dice.throw());
        }
    }
    let stopped = stop::asked();
    Ok((arms.into_iter().map(|arm| finish(arm, cache, stopped, &mut dice)).collect(), stopped))
}

fn check(options: &Options) -> anyhow::Result<()> {
    let largest = options.blocks.iter().max().copied().unwrap_or(0);
    let most = options.depths.iter().max().copied().unwrap_or(0);
    let good = |block: &u64| *block > 0 && block.is_multiple_of(ALIGNMENT as u64) && *block <= 64 << 20;
    anyhow::ensure!(options.blocks.iter().all(good) && largest > 0, "a block is a multiple of 4k, up to 64m");
    anyhow::ensure!((1..=256).contains(&most) && !options.depths.contains(&0), "a depth is from 1 to 256");
    let needed = largest * u64::from(most);
    anyhow::ensure!(
        options.size >= needed && options.size.is_multiple_of(largest),
        "the file has to have room for {most} blocks of {largest} bytes, and be a multiple of one"
    );
    Ok(())
}

/// Makes the file with something in every block that no disk can pack or find twice.
fn make(path: &Path, size: u64) -> anyhow::Result<(File, Cache)> {
    let (file, cache) = open(path).with_context(|| format!("making {}", path.display()))?;
    let mut memory = Memory::new(1 << 20);
    let mut at = 0;
    while at < size {
        anyhow::ensure!(!stop::asked(), "stopped before anything was measured");
        let piece = &mut memory.block()[..(size - at).min(1 << 20) as usize];
        stir(piece, at);
        file.write_all_at(piece, at).context("filling the file")?;
        at += piece.len() as u64;
    }
    file.sync_all().context("filling the file")?;
    Ok((file, cache))
}

#[cfg(target_os = "macos")]
fn open(path: &Path) -> std::io::Result<(File, Cache)> {
    let file = OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(path)?;
    let cache = match rustix::fs::fcntl_nocache(&file, true) {
        Ok(()) => Cache::Avoided,
        Err(_) => Cache::Used,
    };
    Ok((file, cache))
}

#[cfg(not(target_os = "macos"))]
fn open(path: &Path) -> std::io::Result<(File, Cache)> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).mode(0o600);
    options.clone().create_new(true).open(path)?;
    // Not every volume lets the cache be left aside, and some only say so at the first block.
    if let Ok(file) = options.clone().custom_flags(libc::O_DIRECT).open(path)
        && file.write_all_at(Memory::new(ALIGNMENT).block(), 0).is_ok()
    {
        return Ok((file, Cache::Direct));
    }
    Ok((options.open(path)?, Cache::Used))
}

/// Memory for one block, that begins where a disk wants it.
struct Memory {
    bytes: Vec<u8>,
    from: usize,
    size: usize,
}

impl Memory {
    fn new(size: usize) -> Self {
        let bytes = vec![0; size + ALIGNMENT];
        let from = bytes.as_ptr().align_offset(ALIGNMENT);
        Self { bytes, from, size }
    }

    fn block(&mut self) -> &mut [u8] {
        &mut self.bytes[self.from..self.from + self.size]
    }
}

/// Fills it with noise that depends on where it goes.
fn stir(block: &mut [u8], at: u64) {
    let mut dice = Dice::new(at ^ 0x5ca1_ab1e);
    for eight in block.chunks_mut(8) {
        eight.copy_from_slice(&dice.throw().to_ne_bytes()[..eight.len()]);
    }
}

/// One turn of one arm: as many as its depth do the same at once, each in its own thread.
fn once(file: &File, arm: &mut Arm, options: &Options, seed: u64) {
    let (pattern, block) = (arm.pattern, arm.block);
    let blocks = options.size / block;
    // Each one has a part of the file when it goes in order, so that nobody finds what another one has just read.
    let part = blocks / u64::from(arm.depth);
    let start = Instant::now();
    let end = start + options.time;
    let work = |worker: u64| -> (Vec<f64>, Option<String>) {
        let mut memory = Memory::new(block as usize);
        let mut dice = Dice::new(seed.wrapping_add(worker));
        stir(memory.block(), dice.throw());
        let mut next = dice.below(part);
        let mut times = Vec::new();
        // At least one each, however late this thread begins.
        while !stop::asked() && (times.is_empty() || Instant::now() < end) {
            next = if pattern.in_order() { (next + 1) % part } else { dice.below(part) };
            let at = (worker * part + next) * block;
            let bytes = memory.block();
            if !pattern.reads() {
                // Another block each time, for those disks that see when two are the same.
                bytes[..8].copy_from_slice(&dice.throw().to_ne_bytes());
            }
            let before = Instant::now();
            let done = match pattern {
                Pattern::ReadInOrder | Pattern::ReadAnywhere => file.read_exact_at(bytes, at),
                Pattern::WriteInOrder | Pattern::WriteAnywhere => file.write_all_at(bytes, at),
                Pattern::WriteAndSync => file.write_all_at(bytes, at).and_then(|()| Ok(rustix::fs::fsync(file)?)),
                Pattern::WriteForGood => file.write_all_at(bytes, at).and_then(|()| for_good(file)),
            };
            let took = ms(before.elapsed());
            if let Err(problem) = done {
                return (times, Some(problem.kind().to_string()));
            }
            times.push(took);
        }
        (times, None)
    };
    let results: Vec<_> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..u64::from(arm.depth)).map(|worker| scope.spawn(move || work(worker))).collect();
        threads.into_iter().map(|thread| thread.join().unwrap_or((Vec::new(), Some("it broke".to_owned())))).collect()
    });
    let took = start.elapsed();
    let mut count = 0;
    for (times, problem) in results {
        count += times.len();
        arm.times.extend(times);
        if let Some(problem) = problem {
            arm.measure.failed(problem);
        }
    }
    arm.busy += took;
    if count > 0 {
        let seconds = took.as_secs_f64();
        arm.bytes_each_round.push((count as f64 / seconds, count as f64 * block as f64 / seconds));
    }
}

#[cfg(target_os = "macos")]
fn for_good(file: &File) -> std::io::Result<()> {
    Ok(rustix::fs::fcntl_fullfsync(file)?)
}

/// Linux makes no difference: its `fsync` tells the disk to write what it has.
#[cfg(not(target_os = "macos"))]
fn for_good(file: &File) -> std::io::Result<()> {
    Ok(rustix::fs::fsync(file)?)
}

fn finish(arm: Arm, cache: Cache, stopped: bool, dice: &mut Dice) -> Measure {
    let Arm { mut times, mut measure, .. } = arm;
    for (each_second, bytes) in arm.bytes_each_round {
        measure.sample("operations_per_s", Unit::PerSecond, each_second);
        measure.sample("bytes_per_s", Unit::BytesPerSecond, bytes);
    }
    let all = times.len();
    if all > 0 {
        measure.sample("operations", Unit::Count, all as f64);
    }
    if all > KEPT {
        // A drawn part of them, in the order in which they were taken.
        let mut kept: Vec<usize> = (0..all).collect();
        for at in 0..KEPT {
            kept.swap(at, at + dice.below((all - at) as u64) as usize);
        }
        kept.truncate(KEPT);
        kept.sort_unstable();
        kept.iter().for_each(|at| measure.sample("latency_ms", Unit::Ms, times[*at]));
        measure.notes.push(format!("latency_ms has {KEPT} drawn from {all}, and the percentiles are of all of them"));
    } else {
        times.iter().for_each(|time| measure.sample("latency_ms", Unit::Ms, *time));
    }
    times.sort_by(f64::total_cmp);
    // A percentile without samples beyond it is only the largest one.
    for (name, share, needs) in [
        ("latency_ms_p50", 0.5, 1),
        ("latency_ms_p95", 0.95, 20),
        ("latency_ms_p99", 0.99, 100),
        ("latency_ms_p999", 0.999, 1000),
    ] {
        if all >= needs
            && let Some(value) = percentile(&times, share)
        {
            measure.sample(name, Unit::Ms, value);
        }
    }
    match cache {
        Cache::Direct => {}
        Cache::Avoided => {
            let note = "the system was asked not to use its cache (F_NOCACHE), and does not say whether it did";
            measure.notes.push(note.to_owned());
        }
        Cache::Used => {
            measure.notes.push("this volume does not let the cache be left aside: this is memory too".into())
        }
    }
    if cfg!(target_os = "macos") && measure.labels["sync"] == "fsync" {
        measure.notes.push("on a Mac, after fsync the disk may still lose it; full_fsync is the one that lasts".into());
    }
    if stopped {
        measure.notes.push("somebody stopped it before the end".to_owned());
    }
    measure
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Options {
        Options {
            size: 1 << 20,
            blocks: vec![4096, 65_536],
            depths: vec![1, 4],
            time: Duration::from_millis(1),
            rounds: 1,
            seed: 1,
            name: None,
        }
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        assert!(check(&options()).is_ok());
        assert!(check(&Options { blocks: vec![1000], ..options() }).is_err());
        assert!(check(&Options { blocks: vec![], ..options() }).is_err());
        assert!(check(&Options { depths: vec![0], ..options() }).is_err());
        assert!(check(&Options { depths: vec![32], ..options() }).is_err());
        assert!(check(&Options { size: (1 << 20) + 4096, ..options() }).is_err());
    }

    #[test]
    fn memory_begins_where_a_disk_wants_it_and_is_noise() {
        let mut memory = Memory::new(8192);
        assert_eq!(memory.block().as_ptr() as usize % ALIGNMENT, 0);
        assert_eq!(memory.block().len(), 8192);
        stir(memory.block(), 5);
        let one = memory.block().to_vec();
        stir(memory.block(), 6);
        assert_ne!(one, memory.block());
        assert!(one.iter().collect::<std::collections::HashSet<_>>().len() > 250);
    }
}
