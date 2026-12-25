//! More and more runs of Claude Code at once. In each block, an arm goes on with a task from one level to the next while
//! that gets more done, somebody can work, and the machine is not full. Each block begins again with the lowest one,
//! because neither the service nor the machine is the same at every hour.

use crate::experiments::Loaded;
use crate::load::{Climb, Level, full};
use crate::stop::Stop;
use cc_host::Sampler;
use lab_core::event::HostSample;
use lab_core::measure::Measure;
use lab_core::run::{Outcome, RunRecord};
use lab_stats::design::Slot;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

/// The number that says that a climb is over, and with how many at once.
pub(crate) const ENDED: &str = "climb_ended_at_copies";
/// How often somebody looks at the machine while many work on it.
const EACH: Duration = Duration::from_secs(1);
/// So many looks in a row at a full machine are too much. Fewer can be a moment that it gets over by itself.
const PATIENCE: u32 = 10;

/// What the levels below one say of it.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Below {
    /// Why nobody should try this one, and with how many at once that was seen.
    pub enough: Option<(u32, String)>,
    /// Whether somebody could work in one of them, however good the work was.
    pub worked: bool,
}

impl Below {
    /// From the runs of the same climb with fewer at once. So many failures in a row are enough.
    pub fn of(runs: &[&RunRecord], most_failures: u32) -> Self {
        let mut levels = BTreeMap::<u32, Vec<&RunRecord>>::new();
        for run in runs {
            levels.entry(run.copies).or_default().push(run);
        }
        for (copies, runs) in &mut levels {
            // If we were killed while a level was written down, all of it ran again, and some are there twice.
            runs.sort_by_key(|run| std::cmp::Reverse(run.started.utc));
            runs.truncate(*copies as usize);
        }
        let most = most_failures.max(1);
        let (mut climb, mut broken) = (Climb::default(), 0);
        let enough = levels.iter().find_map(|(copies, runs)| {
            // For something that is not their work, and all of them. One alone can have had a bad moment.
            let failed: Option<Vec<&str>> = runs.iter().map(|run| why_it_failed(run)).collect();
            broken = failed.as_ref().map_or(0, |all| broken + all.len());
            let nobody = failed.filter(|_| broken >= most as usize).and_then(|all| all.last().copied());
            let nobody = nobody.map(|why| format!("with {copies} at once nobody could work: {why}"));
            nobody.or_else(|| climb.after(*copies, &together(runs), most)).map(|why| (*copies, why))
        });
        Self { enough, worked: runs.iter().any(|run| could_work(&run.outcome)) }
    }
}

fn could_work(outcome: &Outcome) -> bool {
    matches!(outcome, Outcome::Accepted | Outcome::Rejected { .. } | Outcome::TimedOut)
}

/// What the runs of a level say about the whole experiment. That too many of them fail, or fill the machine, is what a
/// climb looks for, and the other arms go on. Only if nobody could work, neither here nor with fewer, can something be
/// wrong with all of it: then each failure counts, and a machine that was full is one more.
pub(crate) fn for_all(outcomes: Vec<Outcome>, worked_below: bool, too_much: Option<String>) -> Vec<Outcome> {
    let worked = worked_below || outcomes.iter().any(could_work);
    // Whoever stopped them for something else stops everything.
    let counts = |outcome: &Outcome| match outcome {
        Outcome::Stopped { why } => too_much.as_ref() != Some(why),
        _ => !worked,
    };
    let mut left: Vec<_> = outcomes.into_iter().filter(counts).collect();
    if worked {
        left.push(Outcome::Accepted);
    } else if let Some(why) = too_much {
        left.push(Outcome::Failed { why });
    }
    left
}

fn why_it_failed(run: &RunRecord) -> Option<&str> {
    match &run.outcome {
        Outcome::Failed { why } => Some(why),
        _ => None,
    }
}

/// What the runs of a level did together: how much was accepted in the time of the slowest one.
fn together(runs: &[&RunRecord]) -> Level {
    let accepted = runs.iter().filter(|run| run.outcome.accepted()).count();
    let took_ms = runs.iter().filter_map(|run| run.took_ms()).fold(0.0, f64::max);
    let none = runs.iter().map(|run| &run.outcome).find(|_| accepted == 0);
    Level {
        outcome: none.cloned().unwrap_or(Outcome::Accepted),
        measure: Measure::new("claude"),
        per_s: accepted as f64 / (took_ms / 1e3).max(1e-9),
        machine: HostSample::default(),
    }
}

/// Whether a run is of the climb of this place: the same arm with the same task, in the same block, with its caches alike.
pub(crate) fn is_of(loaded: &Loaded, slot: &Slot, run: &RunRecord) -> bool {
    run.arm == loaded.arms[slot.arm].arm.name
        && run.task.as_ref() == loaded.tasks.get(slot.task).map(|task| &task.id)
        && (run.block, run.cache) == (slot.block, slot.cache)
}

/// Whether the climb of this place ended at its level or below, and one of these runs says why.
pub(crate) fn is_over<'a>(loaded: &Loaded, slot: &Slot, runs: impl IntoIterator<Item = &'a RunRecord>) -> bool {
    let says = |run: &RunRecord| run.copies <= slot.copies && run.metrics.contains_key(ENDED);
    runs.into_iter().any(|run| says(run) && is_of(loaded, slot, run))
}

/// Why the machine should not get more now. `when` is a file for tests, which cannot fill a machine: it is full while the
/// file is there.
pub(crate) fn full_now(sampler: &mut Sampler, when: Option<&Path>) -> Option<&'static str> {
    full(&sampler.sample()).or_else(|| when.is_some_and(Path::exists).then_some("the machine is out of memory"))
}

/// Does it while somebody looks at the machine. If that is full for a while, what runs has to stop, and nothing else.
pub(crate) fn watched<T>(disk: &Path, when: Option<&Path>, copies: u32, stop: &Stop, work: impl FnOnce() -> T) -> T {
    let (over, wait) = channel::<()>();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let (mut sampler, mut looks) = (Sampler::new(disk), 0);
            while wait.recv_timeout(EACH) == Err(RecvTimeoutError::Timeout) {
                let why = full_now(&mut sampler, when);
                looks = if why.is_some() { looks + 1 } else { 0 };
                if let Some(why) = why.filter(|_| looks >= PATIENCE) {
                    stop.enough(format!("with {copies} at once {why}"));
                    return;
                }
            }
        });
        let did = work();
        drop(over);
        did
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::run::example;

    fn run(copies: u32, outcome: Outcome, took_ms: f64) -> RunRecord {
        let tvc_ms = outcome.accepted().then_some(took_ms);
        let (first_delivery_ms, validation_ms) = (Some(took_ms), Some(0.0));
        RunRecord { copies, outcome, tvc_ms, first_delivery_ms, validation_ms, ..example("A", took_ms) }
    }

    fn after(levels: &[(u32, u32, f64)], other: &Outcome) -> Below {
        // So many at once, so many of them accepted, and what each one took.
        let runs = levels.iter().flat_map(|&(copies, accepted, took_ms)| {
            (0..copies)
                .map(move |at| run(copies, if at < accepted { Outcome::Accepted } else { other.clone() }, took_ms))
        });
        let runs: Vec<_> = runs.collect();
        Below::of(&runs.iter().collect::<Vec<_>>(), 3)
    }

    #[test]
    fn it_goes_on_while_more_gets_done() {
        let wrong = Outcome::Rejected { failed: vec!["says hello".to_owned()] };
        assert_eq!(after(&[], &wrong), Below::default());
        assert_eq!(after(&[(1, 1, 600.0), (2, 2, 610.0), (4, 3, 700.0)], &wrong), Below { enough: None, worked: true });
        // Work that is wrong in one level is not the end, and as much as before in two of them is.
        assert_eq!(after(&[(1, 1, 600.0), (2, 0, 610.0), (4, 4, 700.0)], &wrong).enough, None);
        let (at, why) = after(&[(1, 1, 600.0), (2, 2, 600.0), (4, 4, 1200.0), (8, 8, 2500.0)], &wrong).enough.unwrap();
        assert!(at == 8 && why.contains("from 2 at once on"), "{at}: {why}");
        assert_eq!(after(&[(1, 0, 1.0), (2, 0, 1.0), (4, 0, 1.0)], &wrong).enough.unwrap().0, 4);
    }

    #[test]
    fn a_level_that_was_cut_while_it_was_written_down_counts_once() {
        let at = |copies: u32, minute: u64, took_ms: f64| {
            let mut one = run(copies, Outcome::Accepted, took_ms);
            one.started = one.started.plus(Duration::from_secs(60 * minute));
            one
        };
        // Two of four were written, and later all of them ran again. Four at once do no more than two.
        let mut runs = vec![at(1, 0, 600.0), at(2, 1, 600.0), at(2, 1, 600.0), at(4, 2, 1200.0), at(4, 2, 1200.0)];
        runs.extend((0..4).map(|_| at(4, 9, 1200.0)));
        runs.extend((0..8).map(|_| at(8, 10, 2400.0)));
        let (at, why) = Below::of(&runs.iter().collect::<Vec<_>>(), 3).enough.unwrap();
        assert!(at == 8 && why.contains("from 2 at once on"), "{at}: {why}");
    }

    #[test]
    fn what_is_too_much_for_one_arm_does_not_end_the_others() {
        let failed = || Outcome::Failed { why: "the service is overloaded".to_owned() };
        let stopped = |why: &str| Outcome::Stopped { why: why.to_owned() };
        let wrong = Outcome::Rejected { failed: vec!["says hello".to_owned()] };
        let full = || Some("with 4 at once the machine is out of memory".to_owned());
        let cut = || stopped(&full().unwrap());
        // Work that is wrong is work too, with fewer at once or here.
        for outcomes in [vec![failed(); 4], vec![cut(); 4], vec![Outcome::TimedOut, cut(), failed()]] {
            assert_eq!(for_all(outcomes, true, full()), [Outcome::Accepted]);
        }
        assert_eq!(for_all(vec![wrong.clone(), failed(), failed(), failed()], false, None), [Outcome::Accepted]);
        assert_eq!(for_all(vec![wrong, cut()], false, full()), [Outcome::Accepted]);
        // Nobody ever did any.
        assert_eq!(for_all(vec![failed(), failed()], false, None), [failed(), failed()]);
        assert_eq!(
            for_all(vec![cut(), cut(), failed()], false, full()),
            [failed(), Outcome::Failed { why: full().unwrap() }]
        );
        // Whoever says stop, or runs out of money, ends all.
        let ends = for_all(vec![Outcome::Accepted, stopped("the money is spent")], true, None);
        assert_eq!(ends, [stopped("the money is spent"), Outcome::Accepted]);
    }

    #[test]
    fn it_ends_when_nobody_can_work() {
        let busy = Outcome::Failed { why: "the service is overloaded".to_owned() };
        // A bad moment of one alone.
        assert_eq!(after(&[(1, 0, 1.0)], &busy), Below::default());
        assert_eq!(after(&[(1, 0, 1.0), (2, 1, 600.0)], &busy), Below { enough: None, worked: true });
        for (levels, last) in [(&[(1, 1, 600.0), (4, 0, 1.0)][..], 4), (&[(1, 0, 1.0), (2, 0, 1.0)], 2)] {
            let (at, why) = after(levels, &busy).enough.unwrap();
            assert!(at == last && why.contains("nobody could work: the service is overloaded"), "{at}: {why}");
        }
    }
}
