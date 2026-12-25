//! What Cargo wants now, and who has to do what. The rules are in [`super::turns`], and here they are carried out.

use super::needs::Wanted;
use super::turns::{Order, Rules, Turns};
use crate::spread::work::Ran;
use anyhow::{Context, Result};
use jobserver::Client;
use rustix::process::{Pid, Signal, kill_process};
use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::Write;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How often somebody looks whether a library has worked for long enough to be worth the way.
const LOOK: Duration = Duration::from_millis(50);

/// How many turns there are at the end for those who still wait for one. Whoever takes them back waits among others.
const LAST: u32 = 64;

/// The code of a library that another machine has made, and that is good here.
pub(super) struct Theirs {
    pub machine: String,
    /// The name of the file.
    pub file: String,
    /// What came back. It is there as long as this is.
    pub ran: Ran,
}

/// Something that Cargo wants, while it lasts.
struct Unit {
    /// The turns for more threads go in here, and its compiler takes them out.
    threads: File,
    begun: bool,
    wanted: Option<Arc<Wanted>>,
    /// The compiler of this machine. Its number is forgotten before anybody asks how it ended: later it can be of
    /// somebody else.
    compiler: Option<Pid>,
    /// Whether our metadata is there.
    coded: bool,
    theirs: Option<Theirs>,
    /// Tells another machine that nobody needs its work any more.
    stop: Arc<AtomicBool>,
}

/// Something that another machine has to make.
pub(super) struct Taken {
    pub id: u64,
    pub wanted: Arc<Wanted>,
    pub stop: Arc<AtomicBool>,
}

struct State {
    turns: Turns,
    units: BTreeMap<u64, Unit>,
    next: u64,
    /// Libraries that are done here, and that another machine makes again to compare them.
    again: VecDeque<Arc<Wanted>>,
    over: bool,
    /// How many turns more than processors Cargo should have, and how many it has got.
    more: u32,
    given: u32,
    /// How long all the processors of here together have had work, until the last change.
    worked: Duration,
    changed: Duration,
}

/// Where everybody looks what there is to do.
pub(super) struct Desk {
    state: Mutex<State>,
    change: Condvar,
    start: Instant,
    processors: u32,
    /// The turns that Cargo shares with build scripts and with what those start, as GNU make has them.
    cargo: Client,
}

/// Something that Cargo wants. It ends when this goes away.
pub(super) struct Turn<'a> {
    desk: &'a Desk,
    id: u64,
}

impl Desk {
    pub fn new(rules: Rules) -> Result<Self> {
        let state = State {
            turns: Turns::new(rules),
            units: BTreeMap::new(),
            next: 0,
            again: VecDeque::new(),
            over: false,
            more: 0,
            given: 0,
            worked: Duration::ZERO,
            changed: Duration::ZERO,
        };
        let processors = rules.processors.max(1);
        // Everybody has one that they never ask for. The pipe has no name, because an older make gives up if it has one.
        let cargo = Client::new(processors as usize - 1).context("the turns of Cargo")?;
        Ok(Self { state: Mutex::new(state), change: Condvar::new(), start: Instant::now(), processors, cargo })
    }

    /// Tells Cargo where its turns are.
    pub fn turns_for(&self, cargo: &mut Command) {
        self.cargo.configure(cargo);
    }

    /// Gives Cargo the turns that it should have.
    fn give(&self, state: &mut State) {
        while state.given < state.more && self.cargo.release_raw().is_ok() {
            state.given += 1;
        }
    }

    /// Takes back those that Cargo has too many of, until it ends. It has them in its hands until something is done, so
    /// somebody has to wait for them.
    pub fn take_back(&self) {
        let mut state = self.lock();
        while !state.over {
            if state.given <= state.more {
                state = self.wait(state);
                continue;
            }
            drop(state);
            let taken = self.cargo.acquire_raw();
            state = self.lock();
            if taken.is_err() {
                return;
            }
            state.given -= 1;
            // Meanwhile it can need it again.
            self.give(&mut state);
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for the next change.
    fn wait<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        self.change.wait(state).unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes something, and tells everybody what they have to do now.
    fn act<T>(&self, change: impl FnOnce(&mut State, Duration) -> T) -> T {
        let mut state = self.lock();
        let now = self.start.elapsed();
        let threads = state.turns.threads().min(self.processors);
        let since = std::mem::replace(&mut state.changed, now);
        state.worked += now.saturating_sub(since) * threads;
        let result = change(&mut state, now);
        for (id, order) in state.turns.deal(now) {
            let Some(unit) = state.units.get_mut(&id) else { continue };
            // A compiler that has just ended does not hear any of it.
            let tell = |signal| unit.compiler.map(|compiler| kill_process(compiler, signal));
            match order {
                Order::Begin => unit.begun = true,
                Order::Stop => drop(tell(Signal::STOP)),
                Order::GoOn => drop(tell(Signal::CONT)),
                Order::More(many) => drop(unit.threads.write_all(&vec![b'+'; many as usize])),
            }
        }
        state.more = state.turns.more();
        self.give(&mut state);
        drop(state);
        self.change.notify_all();
        result
    }

    /// Cargo wants something compiled. `threads` is a pipe with a name, open at both ends. Of what `stays`, nobody says
    /// when its metadata is done.
    pub fn arrive(&self, threads: File, stays: bool) -> Turn<'_> {
        let id = self.act(|state, _| {
            let id = state.next;
            state.next += 1;
            let unit = Unit {
                threads,
                begun: false,
                wanted: None,
                compiler: None,
                coded: false,
                theirs: None,
                stop: Arc::default(),
            };
            state.units.insert(id, unit);
            state.turns.arrive(id, stays);
            id
        });
        Turn { desk: self, id }
    }

    /// There is no other machine any more.
    pub fn alone(&self) {
        self.act(|state, _| state.turns.alone());
    }

    /// Cargo has ended. If it did not end well, nobody compares anything any more.
    pub fn over(&self, fine: bool) {
        self.act(|state, _| {
            state.over = true;
            if !fine {
                state.again.clear();
            }
        });
        for _ in 0..LAST {
            let _ = self.cargo.release_raw();
        }
    }

    pub fn is_over(&self) -> bool {
        self.lock().over
    }

    /// How long this machine has worked, if all of its processors had always worked at once.
    pub fn worked_ms(&self) -> f64 {
        self.act(|state, _| state.worked).as_secs_f64() * 1000.0 / f64::from(self.processors)
    }

    /// Somebody else makes this library again when they can.
    pub fn compare(&self, wanted: Arc<Wanted>) {
        self.act(|state, _| state.again.push_back(wanted));
    }

    /// How many libraries nobody has compared.
    pub fn left(&self) -> usize {
        self.lock().again.len()
    }

    /// Waits for something that another machine can make. Nothing: there will be no more, or the machine does not go on.
    pub fn next(&self, goes_on: impl Fn() -> bool) -> Option<Taken> {
        let mut state = self.lock();
        while goes_on() {
            if let Some(wanted) = state.again.pop_front() {
                return Some(Taken { id: u64::MAX, wanted, stop: Arc::default() });
            }
            if state.over {
                return None;
            }
            let now = self.start.elapsed();
            let id = state.turns.take(now);
            if let Some((id, unit)) = id.and_then(|id| Some((id, state.units.get(&id)?)))
                && let Some(wanted) = &unit.wanted
            {
                return Some(Taken { id, wanted: wanted.clone(), stop: unit.stop.clone() });
            }
            state = self.change.wait_timeout(state, LOOK).unwrap_or_else(PoisonError::into_inner).0;
        }
        None
    }

    /// Waits for our metadata of what somebody has taken. False if nobody needs their work any more.
    pub fn wait_for_metadata(&self, id: u64) -> bool {
        let mut state = self.lock();
        loop {
            match state.units.get(&id) {
                Some(unit) if unit.compiler.is_some() && unit.coded => return true,
                // It can only have ended, because nobody takes what has not begun.
                Some(unit) if unit.compiler.is_none() => return false,
                Some(_) => state = self.wait(state),
                None => return false,
            }
        }
    }

    /// Another machine has made it. Ends the compiler of here, if it is still there.
    pub fn made(&self, id: u64, theirs: Theirs) {
        self.act(|state, _| {
            if let Some(unit) = state.units.get_mut(&id)
                && let Some(compiler) = unit.compiler
            {
                unit.theirs = Some(theirs);
                let _ = kill_process(compiler, Signal::KILL);
            }
        });
    }

    /// The other machine could not make it, and this one goes on.
    pub fn failed(&self, id: u64) {
        self.act(|state, _| state.turns.failed(id));
    }
}

impl Turn<'_> {
    /// Waits until it can begin.
    pub fn wait(&self) {
        let mut state = self.desk.lock();
        while !state.units.get(&self.id).is_none_or(|unit| unit.begun) {
            state = self.desk.wait(state);
        }
    }

    fn change(&self, change: impl FnOnce(&mut State, &mut Unit, Duration)) {
        self.desk.act(|state, now| {
            // It goes out for a moment, so that both can change.
            if let Some(mut unit) = state.units.remove(&self.id) {
                change(state, &mut unit, now);
                state.units.insert(self.id, unit);
            }
        });
    }

    /// Its compiler runs.
    pub fn runs(&self, compiler: Option<Pid>) {
        self.change(|_, unit, _| unit.compiler = compiler);
    }

    /// We know what it needs, so another machine may take it.
    pub fn offer(&self, wanted: Arc<Wanted>) {
        self.change(|state, unit, _| {
            unit.wanted = Some(wanted);
            state.turns.offer(self.id);
        });
    }

    /// Its metadata is done.
    pub fn coded(&self) {
        self.change(|state, unit, now| {
            unit.coded = true;
            state.turns.coded(self.id, now);
        });
    }

    /// Its compiler has said its last word, and only has to go. Says whether another machine was first.
    pub fn done(&self) -> Option<Theirs> {
        let mut theirs = None;
        self.change(|_, unit, _| {
            unit.stop.store(true, Ordering::Relaxed);
            theirs = unit.theirs.take();
            if let Some(compiler) = unit.compiler.take() {
                // If it stands still, it does not go.
                let _ = kill_process(compiler, Signal::CONT);
            }
        });
        theirs
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.desk.act(|state, _| {
            state.turns.end(self.id);
            if let Some(unit) = state.units.remove(&self.id) {
                unit.stop.store(true, Ordering::Relaxed);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_has_turns_for_what_can_wait_and_gives_them_back() {
        let rules = Rules { processors: 3, here: true, least: Duration::ZERO, lines: 2 };
        let desk = Desk::new(rules).unwrap();
        let free = || desk.cargo.available().unwrap();
        let soon = |many| {
            let start = Instant::now();
            while free() != many {
                assert!(start.elapsed() < Duration::from_secs(30), "{} and not {many}", free());
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        std::thread::scope(|scope| {
            scope.spawn(|| desk.take_back());
            assert_eq!(free(), 2);
            let wanted = Arc::new(Wanted { library: Default::default(), folder: String::new(), env: BTreeMap::new() });
            let turns: Vec<_> = (0..3).map(|_| desk.arrive(tempfile::tempfile().unwrap(), false)).collect();
            for (turn, many) in turns.iter().zip([3, 4, 4]) {
                turn.offer(wanted.clone());
                turn.coded();
                assert_eq!(free(), many);
            }
            // Cargo has all of them in its hands, and gives them back one by one.
            (0..4).for_each(|_| desk.cargo.acquire_raw().unwrap());
            drop(turns);
            for many in [0, 0, 1, 2] {
                desk.cargo.release_raw().unwrap();
                soon(many);
            }
            // Whoever waits for one hears that all is over.
            let turn = desk.arrive(tempfile::tempfile().unwrap(), false);
            turn.offer(wanted);
            turn.coded();
            soon(3);
            (0..3).for_each(|_| desk.cargo.acquire_raw().unwrap());
            drop(turn);
            desk.over(true);
        });
    }
}
