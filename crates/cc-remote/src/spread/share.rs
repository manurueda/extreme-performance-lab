//! Who does which part. Whoever is free takes the next one, and what somebody could not end goes to another.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

/// How it went when one machine tried one part.
#[derive(Debug)]
pub(crate) enum Attempt<T> {
    /// There is a result, good or bad.
    Done(T),
    /// This part can only be done on this machine, and this is why.
    OnlyHere(String),
    /// The machine cannot go on. Its part goes to another one, and it gets no more.
    Gone(String),
}

/// What came out.
#[derive(Debug)]
pub(crate) struct Shared<T> {
    /// For each part, which machine did it and the result. Nothing if nobody could.
    pub done: Vec<Option<(usize, T)>>,
    /// Machines that could not go on, and why.
    pub gone: Vec<(usize, String)>,
    /// Parts that had to come here, from which machine, and why.
    pub moved: Vec<(usize, usize, String)>,
}

struct State<T> {
    waiting: VecDeque<usize>,
    only_here: Vec<bool>,
    running: usize,
    out: Shared<T>,
}

fn lock<T>(state: &Mutex<State<T>>) -> MutexGuard<'_, State<T>> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Shares the parts. `only_here` has one word for each part, and `is_here` one for each machine. It ends when every part
/// has a result, or when nobody is left who could give one.
pub(crate) fn share<T: Send>(
    only_here: Vec<bool>,
    is_here: &[bool],
    each: impl Fn(usize, usize) -> Attempt<T> + Sync,
) -> Shared<T> {
    let out = Shared { done: only_here.iter().map(|_| None).collect(), gone: Vec::new(), moved: Vec::new() };
    let state = Mutex::new(State { waiting: (0..only_here.len()).collect(), only_here, running: 0, out });
    let change = Condvar::new();
    let work = |machine: usize, here: bool| {
        loop {
            let mut now = lock(&state);
            let part = loop {
                // What only this machine can do goes first, so that it does not end alone with all of it.
                let first = now.waiting.iter().position(|part| here && now.only_here[*part]);
                let at = first.or_else(|| now.waiting.iter().position(|part| here || !now.only_here[*part]));
                if let Some(part) = at.and_then(|at| now.waiting.remove(at)) {
                    break part;
                }
                // What others are doing can still come back.
                if now.running == 0 {
                    return;
                }
                now = change.wait(now).unwrap_or_else(PoisonError::into_inner);
            };
            now.running += 1;
            drop(now);
            let attempt = catch_unwind(AssertUnwindSafe(|| each(machine, part)))
                .unwrap_or_else(|_| Attempt::Gone("this program has a mistake".to_owned()));
            let mut now = lock(&state);
            now.running -= 1;
            let ends = matches!(attempt, Attempt::Gone(_));
            match attempt {
                // A part leaves the queue when somebody takes it, and only comes back without a result. So there is
                // never a second one, and if there were, the first one stays.
                Attempt::Done(result) => drop(now.out.done[part].get_or_insert((machine, result))),
                Attempt::OnlyHere(why) => {
                    now.only_here[part] = true;
                    now.waiting.push_front(part);
                    now.out.moved.push((part, machine, why));
                }
                Attempt::Gone(why) => {
                    now.waiting.push_front(part);
                    now.out.gone.push((machine, why));
                }
            }
            drop(now);
            change.notify_all();
            if ends {
                return;
            }
        }
    };
    std::thread::scope(|scope| {
        for (machine, here) in is_here.iter().enumerate() {
            let work = &work;
            scope.spawn(move || work(machine, *here));
        }
    });
    state.into_inner().unwrap_or_else(PoisonError::into_inner).out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicUsize, Ordering};

    proptest::proptest! {
        #[test]
        fn every_part_has_one_result_while_somebody_is_left(
            parts in 0_usize..30,
            // After how many parts each of the others dies.
            lives in proptest::collection::vec(0_usize..8, 0..5),
            odd in 1_usize..7,
        ) {
            let mut is_here = vec![false; lives.len()];
            is_here.push(true);
            let did: Vec<_> = is_here.iter().map(|_| AtomicUsize::new(0)).collect();
            let shared = share(vec![false; parts], &is_here, |machine, part| {
                let before = did[machine].fetch_add(1, Ordering::SeqCst);
                if !is_here[machine] && before >= lives[machine] {
                    return Attempt::Gone("dead".into());
                }
                if !is_here[machine] && part % odd == 0 {
                    return Attempt::OnlyHere("odd".into());
                }
                Attempt::Done(part)
            });
            proptest::prop_assert!(shared.gone.iter().all(|(machine, _)| !is_here[*machine]));
            for (part, done) in shared.done.iter().enumerate() {
                let (machine, result) = done.as_ref().unwrap();
                proptest::prop_assert_eq!(*result, part);
                proptest::prop_assert!(is_here[*machine] || part % odd != 0);
            }
        }
    }

    #[test]
    fn who_waits_gets_what_the_dead_one_had() {
        // Both have one part when the first one dies.
        let both = Barrier::new(2);
        let shared = share(vec![false; 2], &[false, false], |machine, part| {
            if machine == 0 {
                both.wait();
                return Attempt::Gone("dead".into());
            }
            static TIMES: AtomicUsize = AtomicUsize::new(0);
            if TIMES.fetch_add(1, Ordering::SeqCst) == 0 {
                both.wait();
            }
            Attempt::Done(part)
        });
        assert!(shared.done.iter().all(|done| done.as_ref().is_some_and(|(machine, _)| *machine == 1)));
        assert_eq!(shared.gone.len(), 1);
    }

    #[test]
    fn it_ends_though_nobody_can() {
        let dead = share(vec![false; 3], &[false, false], |_, _| Attempt::<()>::Gone("dead".into()));
        assert!(dead.done.iter().all(Option::is_none) && dead.gone.len() == 2);
        let moved = share(vec![false, true], &[false], |_, _| Attempt::<()>::OnlyHere("no".into()));
        assert!(moved.done.iter().all(Option::is_none) && moved.moved.len() == 1);
        let broken = share(vec![false], &[false, true], |machine, _| {
            assert!(machine == 1, "a mistake");
            Attempt::Done(())
        });
        assert_eq!(broken.done[0].as_ref().map(|(machine, ())| *machine), Some(1));
    }
}
