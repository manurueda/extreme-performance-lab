//! What changes with the time that a session has: only arithmetic, over the pieces that ended.
//!
//! A task takes what it takes, so a piece is only compared with other pieces of the same task: those of the second half
//! of the session with those of the first one.

use super::state::{Piece, Recalled, Used};
use lab_core::Observed;
use lab_core::run::Outcome;
use lab_stats::median;
use std::collections::BTreeMap;

/// With fewer looks than this in one process, nobody can say how its memory grows.
const FEWEST_LOOKS: usize = 3;

/// All the numbers of a session that ran for so long.
pub fn metrics(pieces: &[Piece], recalls: &[Recalled], ran_ms: f64) -> BTreeMap<String, Observed<f64>> {
    let mut all = BTreeMap::new();
    let mut put = |name: &str, value: Observed<f64>| _ = all.insert(name.to_owned(), value);
    let accepted: Vec<&Piece> = pieces.iter().filter(|piece| piece.outcome.accepted()).collect();
    let known = |count: usize| Observed::Known(count as f64);
    put("pieces", known(pieces.len()));
    put("pieces_accepted", known(accepted.len()));
    let hours = ran_ms / 3_600_000.0;
    let speed = (hours > 0.0).then(|| accepted.len() as f64 / hours);
    put("pieces_per_h", Observed::from_option(speed, "it took no time"));

    let middle = |of: Vec<f64>, nobody: &str| Observed::from_option(median(&of), nobody);
    let whole = |piece: &&&Piece| piece.cuts == 0;
    let times = |cut: bool| accepted.iter().filter(|one| whole(one) != cut).filter_map(|one| one.tvc_ms).collect();
    put("piece_tvc_ms_p50", middle(times(false), "no piece was accepted without a cut"));
    put("piece_tvc_cut_ms_p50", middle(times(true), "no piece that was cut was accepted"));
    let first = pieces.iter().filter(|one| one.cuts == 0).filter_map(|one| one.first_request_ms).collect();
    put("piece_first_request_ms_p50", middle(first, "nobody saw the first request of a piece that was not cut"));

    let good: Vec<&Piece> = accepted.iter().filter(whole).copied().collect();
    put("drift_tvc_ratio", drift(&good, |piece| piece.tvc_ms));
    put("drift_cost_ratio", drift(&good, |piece| Some(piece.used.cost_usd)));
    put("drift_requests_ratio", drift(&good, |piece| Some(f64::from(piece.requests))));
    let (first, second) = pieces.split_at(pieces.len() / 2);
    for (name, half) in [("accepted_first_ratio", first), ("accepted_second_ratio", second)] {
        let rate = (!half.is_empty())
            .then(|| half.iter().filter(|piece| piece.outcome.accepted()).count() as f64 / half.len() as f64);
        put(name, Observed::from_option(rate, "there are too few pieces"));
    }

    put("memory_each_hour_bytes", growth(pieces));
    let most = |of: fn(&Piece) -> Option<u64>| pieces.iter().filter_map(of).max().map(|one| one as f64);
    put("piece_rss_bytes", Observed::from_option(most(|piece| piece.rss_bytes), "nobody measured it"));
    put("context_tokens", Observed::from_option(most(|piece| piece.context_tokens), "no request says it"));
    for (name, half) in [("cache_share_first", first), ("cache_share_second", second)] {
        let used = half.iter().map(|piece| piece.used).fold(Used::default(), Used::plus);
        put(name, Observed::from_option(used.usage.cache_share(), "nobody counted the tokens"));
    }

    let asked: Vec<f64> = recalls.iter().filter_map(|one| one.right).collect();
    let nobody = "nobody asked for any fact, or nobody answered";
    put("facts_right_first_ratio", Observed::from_option(asked.first().copied(), nobody));
    put("facts_right_ratio", Observed::from_option(asked.last().copied(), nobody));
    all
}

/// How many times more the second half of the pieces of a task has than the first one, for every task that has both. The
/// geometric mean of all of them. One in the middle is in none.
fn drift(pieces: &[&Piece], of: impl Fn(&Piece) -> Option<f64>) -> Observed<f64> {
    let mut tasks = BTreeMap::<&str, Vec<f64>>::new();
    for piece in pieces {
        if let Some(value) = of(piece).filter(|value| *value > 0.0) {
            tasks.entry(piece.task.as_str()).or_default().push(value);
        }
    }
    let ratios: Vec<f64> = tasks
        .values()
        .filter_map(|all| {
            let half = all.len() / 2;
            Some((median(&all[all.len() - half..])? / median(&all[..half])?).ln())
        })
        .collect();
    let mean = (!ratios.is_empty()).then(|| lab_stats::describe::mean(&ratios).exp());
    Observed::from_option(mean, "no task was accepted twice without a cut")
}

/// How much more memory Claude Code has after each hour: the median of the slopes between any two looks at the same
/// process (Theil and Sen), so that one odd look changes nothing.
fn growth(pieces: &[Piece]) -> Observed<f64> {
    let mut processes = BTreeMap::<u32, Vec<(f64, f64)>>::new();
    for piece in pieces {
        if let Some(rss) = piece.rss_bytes {
            processes.entry(piece.process).or_default().push((piece.from_ms, rss as f64));
        }
    }
    let mut slopes = Vec::new();
    for looks in processes.values().filter(|looks| looks.len() >= FEWEST_LOOKS) {
        for (at, one) in looks.iter().enumerate() {
            let later = looks[at + 1..].iter().filter(|other| other.0 > one.0);
            slopes.extend(later.map(|other| (other.1 - one.1) / (other.0 - one.0) * 3_600_000.0));
        }
    }
    Observed::from_option(median(&slopes), "no process lived for three pieces")
}

/// How the session itself ended.
pub fn outcome(pieces: &[Piece]) -> Outcome {
    // That a piece is wrong is one of the things that we want to know, and not a failure of the session.
    let delivered = pieces.iter().any(|piece| matches!(piece.outcome, Outcome::Accepted | Outcome::Rejected { .. }));
    if delivered { Outcome::Accepted } else { Outcome::Rejected { failed: vec!["no piece was delivered".to_owned()] } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::event::Usage;

    fn piece(number: u32, task: &str, tvc_ms: f64) -> Piece {
        Piece {
            number,
            task: task.into(),
            outcome: Outcome::Accepted,
            from_ms: f64::from(number) * 600_000.0,
            tvc_ms: Some(tvc_ms),
            cuts: 0,
            process: 1,
            used: Used {
                usage: Usage { input: 10, output: 10, cache_read: 90, cache_write: 0 },
                cost_usd: tvc_ms / 1000.0,
            },
            requests: 4,
            compactions: 0,
            context_tokens: Some(1000 * u64::from(number)),
            rss_bytes: Some(100_000_000 + 1_000_000 * u64::from(number)),
            first_request_ms: Some(10.0 * f64::from(number)),
        }
    }

    fn value(all: &BTreeMap<String, Observed<f64>>, name: &str) -> f64 {
        *all[name].value().unwrap_or_else(|| panic!("{name} is {:?}", all[name]))
    }

    #[test]
    fn a_session_that_gets_slower_is_told_from_tasks_that_are_longer() {
        // The second task takes ten times as long, and both take double in the second half.
        let pieces: Vec<Piece> = [(1, "a", 1.0), (2, "b", 10.0), (3, "a", 1.0), (4, "b", 10.0)]
            .into_iter()
            .chain([(5, "a", 2.0), (6, "b", 20.0), (7, "a", 2.0), (8, "b", 20.0)])
            .map(|(number, task, time)| piece(number, task, time * 1000.0))
            .collect();
        let all = metrics(&pieces, &[], 3_600_000.0);
        assert!((value(&all, "drift_tvc_ratio") - 2.0).abs() < 1e-9);
        assert!((value(&all, "drift_requests_ratio") - 1.0).abs() < 1e-9);
        assert_eq!((value(&all, "pieces_per_h"), value(&all, "context_tokens")), (8.0, 8000.0));
        // A million bytes each ten minutes.
        assert!((value(&all, "memory_each_hour_bytes") - 6e6).abs() < 1.0);
        assert!((value(&all, "cache_share_first") - 0.9).abs() < 1e-9);
        assert_eq!(all["facts_right_ratio"].value(), None);
    }

    #[test]
    fn what_was_cut_or_is_wrong_is_not_in_a_time() {
        let mut pieces: Vec<Piece> = (1..=4).map(|number| piece(number, "a", 1000.0)).collect();
        pieces[3].cuts = 1;
        pieces[3].tvc_ms = Some(9000.0);
        pieces[1].outcome = Outcome::Rejected { failed: vec!["tests".into()] };
        pieces[1].tvc_ms = None;
        pieces[2].process = 2;
        let recalls =
            [(1, Some(1.0)), (3, None), (4, Some(0.5))].map(|(pieces, right)| Recalled { at_ms: 1.0, pieces, right });
        let all = metrics(&pieces, &recalls, 1_800_000.0);
        assert_eq!((value(&all, "piece_tvc_ms_p50"), value(&all, "piece_tvc_cut_ms_p50")), (1000.0, 9000.0));
        // How a piece ended says nothing about how it began, and one that was cut may have begun twice.
        assert_eq!(value(&all, "piece_first_request_ms_p50"), 20.0);
        assert_eq!((value(&all, "accepted_first_ratio"), value(&all, "accepted_second_ratio")), (0.5, 1.0));
        assert_eq!((value(&all, "facts_right_first_ratio"), value(&all, "facts_right_ratio")), (1.0, 0.5));
        assert_eq!(value(&all, "pieces_per_h"), 6.0);
        // Three looks of a process of which one is another process are only two.
        pieces.truncate(3);
        assert_eq!(metrics(&pieces, &[], 1.0)["memory_each_hour_bytes"].value(), None);
        assert!(outcome(&pieces).accepted());
        assert!(!outcome(&[]).accepted());
    }
}
