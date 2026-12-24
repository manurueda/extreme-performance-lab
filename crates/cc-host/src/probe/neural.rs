//! From which size on it is worth it to rank on the Neural Engine.
//!
//! What a tool next to Claude Code could move there is a search by meaning: every piece of the code is a row of
//! numbers, the question is another one, and the best pieces are those whose product with it is largest. Only that
//! product is measured, with rows that are made up: who turns text into numbers is a model, and there is none here.
//! The inference of Claude is not moved anywhere.
//!
//! The same model is given to Core ML twice, once for the processor alone and once with the Neural Engine allowed, and
//! two ways without Core ML are next to them, because they are what a tool would do without any of this. Core ML says
//! where it plans to run each operation. Nothing says afterwards where it ran, so that stays unknown.

mod spec;

use super::{median, threads};
use anyhow::{Result, bail, ensure};
use clap::Args;
use lab_core::measure::{Measure, Unit};
use std::collections::BTreeMap;
use std::time::Instant;

/// How to ask it.
#[derive(Debug, Args)]
pub struct Options {
    /// The smallest index, in pieces of code or text.
    #[arg(long, default_value_t = 64, value_parser = clap::value_parser!(u64).range(BEST as u64..=262_144))]
    from: u64,
    /// The largest index, in pieces. Each one is four times the one before.
    #[arg(long, default_value_t = 65_536, value_parser = clap::value_parser!(u64).range(BEST as u64..=262_144))]
    to: u64,
    /// How many numbers each piece has.
    #[arg(long, default_value_t = 512, value_parser = clap::value_parser!(u64).range(256..=1024))]
    dimensions: u64,
    /// How many times with each size.
    #[arg(long, default_value_t = 9, value_parser = clap::value_parser!(u32).range(1..=1000))]
    repeat: u32,
    /// How many searches one after another each time. The time is the mean of them.
    #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u32).range(1..=10_000))]
    searches: u32,
}

/// How many of the best pieces are the answer.
const BEST: usize = 10;

/// How far a score may be from the right one, which goes from -1 to 1. Numbers of 16 bits are 0.001 apart near 1, and
/// the pieces that have to be found are 0.05 apart, so with this nobody can put them in another order.
const TOLERANCE: f64 = 0.01;

/// The most numbers in an index: half a GiB for us, and as much for the model and its copies.
const MOST: u64 = 1 << 27;

/// Who ranks.
const WAYS: [&str; 4] = ["cpu-one", "cpu-all", "coreml-cpu", NEURAL];
const NEURAL: &str = "coreml-neural";

/// Rows of numbers, each with length 1, and a question whose best answers are known.
struct Index {
    dimensions: usize,
    pieces: Vec<f32>,
    question: Vec<f32>,
    /// The best ones, from the first.
    best: Vec<usize>,
}

fn unit(row: &mut [f32]) {
    let length = row.iter().map(|one| f64::from(*one).powi(2)).sum::<f64>().sqrt().max(1e-12);
    row.iter_mut().for_each(|one| *one = (f64::from(*one) / length) as f32);
}

impl Index {
    /// So many pieces in any direction, and ten of them near the question: one at 0.95, the next one at 0.90, and so
    /// on. With this many dimensions no other one gets near 0.5.
    fn new(count: usize, dimensions: usize) -> Self {
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut row = || {
            let mut row: Vec<f32> = (0..dimensions)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    (seed >> 40) as f32 / (1 << 23) as f32 - 1.0
                })
                .collect();
            unit(&mut row);
            row
        };
        let question = row();
        let mut pieces: Vec<f32> = (0..count).flat_map(|_| row()).collect();
        // From the last one to the first, so that the order of the answer is not the one of the index.
        let best: Vec<usize> = (0..BEST).map(|n| (BEST - 1 - n) * count / BEST).collect();
        for (n, place) in best.iter().enumerate() {
            let near = 0.95 - 0.05 * n as f64;
            let piece = &mut pieces[place * dimensions..(place + 1) * dimensions];
            let along = exact(piece, &question);
            piece.iter_mut().zip(&question).for_each(|(one, q)| *one -= (along * f64::from(*q)) as f32);
            unit(piece);
            let rest = (1.0 - near * near).sqrt();
            for (one, q) in piece.iter_mut().zip(&question) {
                *one = (rest * f64::from(*one) + near * f64::from(*q)) as f32;
            }
        }
        Self { dimensions, pieces, question, best }
    }
}

/// The right score of every piece.
fn right(index: &Index) -> Vec<f64> {
    index.pieces.chunks_exact(index.dimensions).map(|piece| exact(piece, &index.question)).collect()
}

/// The product of two rows, slowly and with all the digits.
fn exact(one: &[f32], other: &[f32]) -> f64 {
    one.iter().zip(other).map(|(a, b)| f64::from(*a) * f64::from(*b)).sum()
}

/// The same as fast as a processor does it, with several sums at once.
fn product(one: &[f32], other: &[f32]) -> f32 {
    let mut sums = [0.0_f32; 32];
    let ((blocks, rest), (others, other_rest)) = (one.as_chunks::<32>(), other.as_chunks::<32>());
    let rest: f32 = rest.iter().zip(other_rest).map(|(a, b)| a * b).sum();
    for (block, other) in blocks.iter().zip(others) {
        for ((sum, a), b) in sums.iter_mut().zip(block).zip(other) {
            *sum += a * b;
        }
    }
    sums.iter().sum::<f32>() + rest
}

fn rank_one(index: &Index) -> Vec<f32> {
    index.pieces.chunks_exact(index.dimensions).map(|piece| product(piece, &index.question)).collect()
}

/// The same with several threads.
fn rank_all(index: &Index, threads: usize) -> Vec<f32> {
    let count = index.pieces.len() / index.dimensions;
    let part = count.div_ceil(threads.max(1)).max(1);
    let mut scores = vec![0.0; count];
    std::thread::scope(|scope| {
        for (scores, pieces) in scores.chunks_mut(part).zip(index.pieces.chunks(part * index.dimensions)) {
            scope.spawn(move || {
                for (score, piece) in scores.iter_mut().zip(pieces.chunks_exact(index.dimensions)) {
                    *score = product(piece, &index.question);
                }
            });
        }
    });
    scores
}

/// The places of the best ones, from the first. What is not a number is the worst.
fn best(scores: &[f32]) -> Vec<usize> {
    let key = |place: &usize| if scores[*place].is_nan() { f32::NEG_INFINITY } else { scores[*place] };
    let order = |a: &usize, b: &usize| key(b).total_cmp(&key(a)).then(a.cmp(b));
    let mut places: Vec<usize> = (0..scores.len()).collect();
    if places.len() > BEST {
        places.select_nth_unstable_by(BEST - 1, order);
        places.truncate(BEST);
    }
    places.sort_by(order);
    places
}

/// How far the worst score is from the right one, and what is wrong with the answer, if anything is.
fn judge(scores: &[f32], right: &[f64], expected: &[usize]) -> (f64, Option<String>) {
    if scores.len() != right.len() {
        return (f64::INFINITY, Some(format!("{} scores for {} pieces", scores.len(), right.len())));
    }
    // A score that is not a number is as far as one can be.
    let far = |(score, right): (&f32, &f64)| {
        let far = (f64::from(*score) - right).abs();
        if far.is_nan() { f64::INFINITY } else { far }
    };
    let worst = scores.iter().zip(right).map(far).fold(0.0, f64::max);
    let problem = if worst > TOLERANCE {
        Some(format!("a score is more than {TOLERANCE} from the right one"))
    } else if best(scores) != expected {
        Some("the best pieces are not the right ones".to_owned())
    } else {
        None
    };
    (worst, problem)
}

/// The nearest number of 16 bits (IEEE 754 binary16), and of two that are as near, the even one.
fn half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = (bits >> 16 & 0x8000) as u16;
    let size = bits & 0x7fff_ffff;
    if size > 0x7f80_0000 {
        return sign | 0x7e00;
    }
    // From 65520 on, the nearest one is infinite.
    if size >= 0x477f_f000 {
        return sign | 0x7c00;
    }
    let (mantissa, shift) = if size >= 0x3880_0000 {
        // The exponent has 112 less there.
        (size - (112 << 23), 13)
    } else {
        // Below the normal ones, the exponent goes into the digits.
        let shift = 126 - (size >> 23).max(1);
        if shift > 24 {
            return sign;
        }
        (size & 0x7f_ffff | u32::from(size >= 0x80_0000) << 23, shift)
    };
    let (whole, rest, middle) = (mantissa >> shift, mantissa & ((1 << shift) - 1), 1 << (shift - 1));
    let up = rest > middle || (rest == middle && whole & 1 == 1);
    sign | (whole + u32::from(up)) as u16
}

/// What a number of 16 bits is.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code, reason = "only Core ML answers with these"))]
fn whole(half: u16) -> f32 {
    let sign = if half & 0x8000 == 0 { 1.0 } else { -1.0 };
    let (exponent, digits) = (i32::from(half >> 10 & 0x1f), f32::from(half & 0x3ff));
    sign * match exponent {
        0 => digits * 2.0_f32.powi(-24),
        31 if digits == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        _ => (1024.0 + digits) * 2.0_f32.powi(exponent - 25),
    }
}

/// Where Core ML plans to run the operations that do something: how many on each device.
type Plan = Result<BTreeMap<&'static str, u32>, String>;

/// The device of a plan in a word.
fn planned_on(plan: &Plan) -> &'static str {
    match plan {
        Ok(devices) if devices.len() > 1 => "mixed",
        Ok(devices) => devices.keys().next().copied().unwrap_or("unknown"),
        Err(_) => "unknown",
    }
}

/// Whether a time may be called one of the Neural Engine: the plan has all of the work there.
fn is_there(plan: &Plan) -> bool {
    planned_on(plan) == coreml::NEURAL_ENGINE
}

/// What was found out with one size.
#[derive(Debug, Default)]
struct Found {
    pieces: u64,
    /// The median of each way whose answers were all right.
    ms: BTreeMap<&'static str, f64>,
    /// Whether the plan had all of the work on the Neural Engine.
    there: bool,
}

impl Found {
    /// The fastest of the ways that only use the processor.
    fn processor(&self) -> Option<f64> {
        self.ms.iter().filter(|(way, _)| **way != NEURAL).map(|(_, ms)| *ms).min_by(f64::total_cmp)
    }

    fn wins(&self) -> bool {
        self.there && matches!((self.ms.get(NEURAL), self.processor()), (Some(neural), Some(cpu)) if *neural < cpu)
    }
}

/// From how many pieces on it is worth it, there and with every larger index, or why that cannot be said.
fn worth_from(all: &[Found]) -> Result<u64, &'static str> {
    if let Some(found) = all.iter().rev().take_while(|found| found.wins()).last() {
        return Ok(found.pieces);
    }
    let Some(last) = all.last() else { return Err("Nothing was measured") };
    Err(if !last.ms.contains_key(NEURAL) {
        "With the largest index of this probe there was no right answer from it, so nobody knows"
    } else if !last.there {
        "Core ML did not say that it would use the Neural Engine for all of the largest index of this probe, so its \
         time is not one of the Neural Engine"
    } else {
        "Not worth it: the processor was faster with the largest index of this probe"
    })
}

/// After how many searches the time that it took to get ready is won back.
fn repaid(ready_ms: f64, neural_ms: f64, processor_ms: f64) -> Option<f64> {
    (neural_ms < processor_ms).then(|| (ready_ms / (processor_ms - neural_ms)).ceil())
}

pub(super) fn run(options: &Options) -> Result<bool> {
    let engine = match coreml::Engine::find() {
        Ok(engine) => engine,
        Err(why) => bail!("no comparison: {why}"),
    };
    let sizes: Vec<u64> = std::iter::successors(Some(options.from), |size| size.checked_mul(4))
        .take_while(|n| *n <= options.to)
        .collect();
    ensure!(!sizes.is_empty(), "the largest index is smaller than the smallest one");
    ensure!(
        options.to * options.dimensions <= MOST,
        "{} pieces of {} numbers are too much memory: at most {MOST} numbers",
        options.to,
        options.dimensions
    );
    let mut right = true;
    let mut all = Vec::new();
    for pieces in sizes {
        let (found, good) = one_size(&engine, options, pieces)?;
        right &= good;
        all.push(found);
    }
    let mut answer = Measure::new("host.neural.worth")
        .label("way", NEURAL)
        .label("cores", engine.cores().to_string())
        .label("dimensions", options.dimensions.to_string());
    match worth_from(&all) {
        Ok(pieces) => answer.sample("worth_from_count", Unit::Count, pieces as f64),
        Err(why) => answer.notes.push(why.to_owned()),
    }
    answer.notes.push(
        "Against the fastest of the ways that only use the processor, by the median, from that many pieces on. It is \
         of this operation, and of no other one"
            .into(),
    );
    answer.print()?;
    Ok(right)
}

/// Everybody with an index of this size, in turns.
fn one_size(engine: &coreml::Engine, options: &Options, pieces: u64) -> Result<(Found, bool)> {
    let index = Index::new(usize::try_from(pieces)?, usize::try_from(options.dimensions)?);
    let exactly = right(&index);
    let halves = |all: &[f32]| all.iter().map(|one| half(*one)).collect::<Vec<u16>>();
    let question = halves(&index.question);
    let model = spec::model(&halves(&index.pieces), index.dimensions);

    let mut all: BTreeMap<&str, Measure> = WAYS
        .iter()
        .map(|way| {
            let measure = Measure::new("host.neural")
                .label("way", *way)
                .label("count", pieces.to_string())
                .label("dimensions", options.dimensions.to_string());
            (*way, super::state(measure))
        })
        .collect();
    let mut rankers = BTreeMap::new();
    let mut ready_ms = None;
    let mut found = Found { pieces, ..Found::default() };
    for (way, neural) in [("coreml-cpu", false), (NEURAL, true)] {
        let Some(mut measure) = all.remove(way) else { continue };
        match engine.load(&model, neural, index.pieces.len() / index.dimensions) {
            Ok(ranker) => {
                let ms = crate::child::ms(ranker.ready());
                measure.sample("load_ms", Unit::Ms, ms);
                let plan = ranker.plan();
                measure = measure.label("planned_on", planned_on(plan)).label("ran_on", "unknown");
                match plan {
                    Ok(devices) if devices.len() > 1 => {
                        let each: Vec<_> = devices.iter().map(|(device, n)| format!("{n} on {device}")).collect();
                        measure.notes.push(format!("The plan of its operations: {}", each.join(", ")));
                    }
                    Ok(_) => {}
                    Err(why) => measure.notes.push(format!("No plan: {why}")),
                }
                if neural {
                    ready_ms = Some(ms);
                    found.there = is_there(plan);
                    measure.notes.push(
                        "`planned_on` is what Core ML said before running that it prefers. Nothing says where it ran"
                            .into(),
                    );
                    measure.notes.push(
                        "`energy_mj` is what the system counts for this process. It does not say whether the Neural \
                         Engine is in it, so it does not decide anything here"
                            .into(),
                    );
                }
                rankers.insert(way, ranker);
            }
            Err(why) => measure.failed(why),
        }
        all.insert(way, measure);
    }
    drop(model);

    // One round that does not count: the first time everything has to wake up.
    for round in 0..=options.repeat as usize {
        for turn in 0..WAYS.len() {
            let way = WAYS[(round + turn) % WAYS.len()];
            let Some(measure) = all.get_mut(way) else { continue };
            let ranker = rankers.get(way);
            if way.starts_with("coreml") && ranker.is_none() {
                continue;
            }
            let energy = coreml::energy_nj();
            let began = Instant::now();
            let mut scores = Ok(Vec::new());
            for _ in 0..options.searches {
                scores = match ranker {
                    Some(ranker) => ranker.scores(&question),
                    None if way == "cpu-one" => Ok(rank_one(&index)),
                    None => Ok(rank_all(&index, threads())),
                };
                // Choosing the best ones is part of a search.
                match &scores {
                    Ok(scores) => _ = std::hint::black_box(best(scores)),
                    Err(_) => break,
                }
            }
            let took = crate::child::ms(began.elapsed()) / f64::from(options.searches);
            let energy = energy.zip(coreml::energy_nj()).map(|(before, after)| after.saturating_sub(before));
            let (far, problem) = match scores {
                Ok(scores) => judge(&scores, &exactly, &index.best),
                Err(why) => (f64::NAN, Some(why)),
            };
            if let Some(problem) = problem {
                measure.failed(problem);
            } else if round > 0 {
                measure.sample("wall_ms", Unit::Ms, took);
                measure.sample("score_error_ratio", Unit::Ratio, far);
                if let Some(energy) = energy.filter(|nj| *nj > 0) {
                    measure.sample("energy_mj", Unit::Millijoules, energy as f64 / 1e6 / f64::from(options.searches));
                }
            }
        }
    }

    for (way, measure) in &all {
        let samples = measure.metrics.get("wall_ms").map_or(&[][..], |series| &series.samples);
        if let Some(ms) = median(samples).filter(|_| measure.failures.is_empty())
            && let Some(way) = WAYS.iter().find(|one| *one == way)
        {
            found.ms.insert(way, ms);
        }
    }
    if let Some(measure) = all.get_mut(NEURAL) {
        // Still with the model there: it is what the system counts for this process and that device.
        if let Some(bytes) = coreml::neural_bytes().filter(|_| rankers.contains_key(NEURAL)) {
            measure.sample("neural_footprint_bytes", Unit::Bytes, bytes as f64);
        }
        if let (Some(ready), Some(neural), Some(cpu)) = (ready_ms, found.ms.get(NEURAL), found.processor())
            && let Some(searches) = repaid(ready, *neural, cpu)
        {
            measure.sample("repaid_after_count", Unit::Count, searches);
        }
    }
    let mut good = true;
    for way in WAYS {
        if let Some(measure) = all.get(way) {
            good &= measure.failures.is_empty();
            measure.print()?;
        }
    }
    Ok((found, good))
}

/// Core ML, on a Mac.
#[cfg(target_os = "macos")]
#[path = "../mac/coreml.rs"]
mod coreml;

/// Core ML is only on a Mac.
#[cfg(not(target_os = "macos"))]
mod coreml {
    use super::Plan;

    pub(super) const NEURAL_ENGINE: &str = "neural-engine";

    pub(super) enum Engine {}

    pub(super) enum Ranker {}

    impl Engine {
        pub(super) fn find() -> Result<Self, String> {
            Err("Core ML and the Neural Engine are only on a Mac".to_owned())
        }

        pub(super) fn cores(&self) -> i64 {
            match *self {}
        }

        pub(super) fn load(&self, _: &[u8], _: bool, _: usize) -> Result<Ranker, String> {
            match *self {}
        }
    }

    impl Ranker {
        pub(super) fn plan(&self) -> &Plan {
            match *self {}
        }

        pub(super) fn ready(&self) -> std::time::Duration {
            match *self {}
        }

        pub(super) fn scores(&self, _: &[u16]) -> Result<Vec<f32>, String> {
            match *self {}
        }
    }

    pub(super) fn energy_nj() -> Option<u64> {
        None
    }

    pub(super) fn neural_bytes() -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everybody_finds_the_pieces_that_were_put_there() {
        for (count, dimensions) in [(BEST, 256), (64, 256), (257, 300), (4096, 512)] {
            let index = Index::new(count, dimensions);
            let right = right(&index);
            for (n, place) in index.best.iter().enumerate() {
                assert!((right[*place] - (0.95 - 0.05 * n as f64)).abs() < 1e-5, "{n}: {}", right[*place]);
            }
            let others = (0..count).filter(|place| !index.best.contains(place)).map(|place| right[place]);
            assert!(others.fold(0.0, f64::max) < 0.5 - 2.0 * TOLERANCE, "{count} {dimensions}");
            assert_eq!(judge(&rank_one(&index), &right, &index.best).1, None);
            for threads in [1, 3, 64] {
                assert_eq!(rank_all(&index, threads), rank_one(&index), "{threads}");
            }
            // What is left of the numbers in 16 bits is enough for the same answer.
            let short = |all: &[f32]| all.iter().map(|one| whole(half(*one))).collect::<Vec<f32>>();
            let coarse = Index { pieces: short(&index.pieces), question: short(&index.question), ..index };
            assert_eq!(judge(&rank_one(&coarse), &right, &coarse.best).1, None);
        }
    }

    #[test]
    fn a_wrong_answer_is_seen() {
        let index = Index::new(100, 256);
        let right = right(&index);
        let good = rank_one(&index);
        let wrong = |change: &dyn Fn(&mut Vec<f32>)| {
            let mut scores = good.clone();
            change(&mut scores);
            judge(&scores, &right, &index.best).1
        };
        assert!(wrong(&|scores| scores[7] += 0.02).unwrap().contains("0.01"));
        assert!(wrong(&|scores| scores[7] = f32::NAN).unwrap().contains("0.01"));
        assert!(wrong(&|scores| _ = scores.pop()).unwrap().contains("99 scores for 100"));
        assert_eq!(wrong(&|scores| scores[7] += 0.001), None);
        let mut other = index.best.clone();
        other.swap(0, 1);
        assert!(judge(&good, &right, &other).1.unwrap().contains("best pieces"));
        assert_eq!(best(&[f32::NAN, 1.0, 2.0, 1.0]), [2, 1, 3, 0]);
    }

    #[test]
    fn sixteen_bits_and_back() {
        // Every number of 16 bits that is one comes back as it was.
        for bits in 0..=u16::MAX {
            let value = whole(bits);
            if value.is_nan() {
                assert_eq!(half(value) & 0x7fff, 0x7e00);
            } else {
                assert_eq!(half(value), bits, "{value}");
            }
        }
        for (value, bits) in [
            (1.0, 0x3c00),
            (-2.0, 0xc000),
            (0.333_251_95, 0x3555),
            (65504.0, 0x7bff),
            (65519.0, 0x7bff),
            (65520.0, 0x7c00),
            (1e-9, 0),
            (f32::MIN_POSITIVE, 0),
            // As near to one as to the other: the even one.
            (1.0 + 1.0 / 2048.0, 0x3c00),
            (1.0 + 3.0 / 2048.0, 0x3c02),
            (2.0_f32.powi(-25), 0),
            (2.0_f32.powi(-25) * 1.5, 1),
            (2.0_f32.powi(-14), 0x0400),
        ] {
            assert_eq!(half(value), bits, "{value}");
        }
        // The nearest one, for any number between two of them.
        for bits in (0..0x7bff_u16).step_by(7) {
            let (low, high) = (whole(bits), whole(bits + 1));
            assert_eq!(half(low + (high - low) * 0.25), bits);
            assert_eq!(half(low + (high - low) * 0.75), bits + 1);
        }
    }

    fn found(pieces: u64, cpu: f64, neural: Option<f64>, there: bool) -> Found {
        let mut ms = BTreeMap::from([("cpu-one", cpu), ("cpu-all", cpu * 3.0), ("coreml-cpu", cpu * 2.0)]);
        ms.extend(neural.map(|ms| (NEURAL, ms)));
        Found { pieces, ms, there }
    }

    #[test]
    fn worth_it_only_where_it_wins_and_was_there() {
        let faster = |pieces| found(pieces, 4.0, Some(3.0), true);
        let slower = |pieces| found(pieces, 1.0, Some(3.0), true);
        assert_eq!(worth_from(&[slower(64), faster(256), faster(1024)]), Ok(256));
        assert_eq!(worth_from(&[faster(64), slower(256), faster(1024)]), Ok(1024));
        assert!(worth_from(&[faster(64), slower(256)]).unwrap_err().contains("processor was faster"));
        // Faster than Core ML on the processor is not enough.
        assert!(worth_from(&[found(64, 1.0, Some(1.5), true)]).is_err());
        // A time that is not one of the Neural Engine says nothing about it.
        assert!(worth_from(&[found(64, 4.0, Some(3.0), false)]).unwrap_err().contains("did not say"));
        assert!(worth_from(&[found(64, 4.0, None, false)]).unwrap_err().contains("no right answer"));
        assert!(worth_from(&[]).is_err());
        assert_eq!((repaid(100.0, 1.0, 1.5), repaid(100.0, 2.0, 1.5)), (Some(200.0), None));
    }

    #[test]
    fn a_plan_that_is_not_all_there_is_not_there() {
        let plan = |all: &[(&'static str, u32)]| Ok(all.iter().copied().collect::<BTreeMap<_, _>>());
        let there = plan(&[(coreml::NEURAL_ENGINE, 3)]);
        assert!(is_there(&there) && planned_on(&there) == "neural-engine");
        let mixed = plan(&[(coreml::NEURAL_ENGINE, 3), ("cpu", 1)]);
        assert!(!is_there(&mixed) && planned_on(&mixed) == "mixed");
        assert_eq!(planned_on(&plan(&[("cpu", 1)])), "cpu");
        assert_eq!((planned_on(&plan(&[])), planned_on(&Err("no".into()))), ("unknown", "unknown"));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn core_ml_finds_the_same() {
        let engine = match coreml::Engine::find() {
            Ok(engine) => engine,
            Err(why) => return eprintln!("skipped: {why}"),
        };
        for count in [BEST, 300, spec::PART + 5] {
            let index = Index::new(count, 256);
            let right = right(&index);
            let halves = |all: &[f32]| all.iter().map(|one| half(*one)).collect::<Vec<u16>>();
            let model = spec::model(&halves(&index.pieces), 256);
            for neural in [false, true] {
                let ranker = engine.load(&model, neural, count).unwrap();
                let scores = ranker.scores(&halves(&index.question)).unwrap();
                assert_eq!(judge(&scores, &right, &index.best).1, None, "{count} {neural}");
                assert!(ranker.scores(&[0; 3]).is_err());
            }
        }
        // What is no model is an error, and not the end of the program.
        assert!(engine.load(b"nonsense", true, 10).is_err());
    }
}
