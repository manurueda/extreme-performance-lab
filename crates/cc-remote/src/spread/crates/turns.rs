//! Whose turn it is: what compiles here now, and what another machine takes.
//!
//! Nothing runs in here and nobody looks at a clock, so the rules can be tested by themselves:
//!
//! - As many compilers work here at once as there are processors, in the order in which Cargo calls them.
//! - A library that has begun goes on until its metadata is done, because others wait for that.
//! - What is left then is its code. If another machine makes it, or could, it stands still while others here have
//!   something more urgent: to begin, or to go on with what no other machine could make.
//! - Another machine gets work only while no processor is free here. If one is, the way costs and gives nothing.
//! - What takes little until its metadata has little code, and is not worth the way.
//! - If both make the same code, the first one counts.
//! - Cargo does as many things at once as there are processors, and one more for each library that can stand still: build
//!   scripts and their compilers of C do not ask us, so it cannot have more than that.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::time::Duration;

/// The most threads that are of any use to one rustc. By default a library is built in 16 pieces.
const MOST: u32 = 16;

/// What somebody has to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Order {
    /// Compile.
    Begin,
    /// Stand still.
    Stop,
    /// Go on.
    GoOn,
    /// Use this many threads more. Nobody takes them back, so while it uses them there can be more threads than
    /// processors.
    More(u32),
}

/// What does not change while it lasts.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rules {
    pub processors: u32,
    /// Whether this machine makes code that others could make.
    pub here: bool,
    /// What takes less than this until its metadata is made here.
    pub least: Duration,
    /// How many libraries all the others make at once.
    pub lines: u32,
}

/// Something that Cargo wants compiled.
#[derive(Debug, Default)]
struct Unit {
    /// Whether a compiler of here works in it now.
    works: bool,
    /// How many threads that one can use.
    threads: u32,
    /// Whether more than one is of any use: its code is being made, or nobody will say when.
    splits: bool,
    /// When it began.
    begun: Option<Duration>,
    /// What it took until its metadata was done.
    first: Option<Duration>,
    /// Whether another machine may take it.
    offered: bool,
    /// Whether another machine makes it now.
    elsewhere: bool,
}

impl Unit {
    /// What its first part has taken until now.
    fn first(&self, now: Duration) -> Duration {
        self.first.unwrap_or_else(|| now.saturating_sub(self.begun.unwrap_or(now)))
    }

    /// Whether only its code is left, and another machine makes it or could.
    fn can_wait(&self) -> bool {
        self.first.is_some() && (self.offered || self.elsewhere)
    }
}

/// Everything that Cargo wants now, by its number.
#[derive(Debug)]
pub(super) struct Turns {
    rules: Rules,
    /// Whether there is another machine.
    others: bool,
    units: BTreeMap<u64, Unit>,
}

impl Turns {
    pub fn new(rules: Rules) -> Self {
        Self { rules: Rules { processors: rules.processors.max(1), ..rules }, others: true, units: BTreeMap::new() }
    }

    /// How many threads there are here for all of them.
    pub fn threads(&self) -> u32 {
        self.units.values().filter(|unit| unit.works).map(|unit| unit.threads).sum()
    }

    /// How many things Cargo can begin besides as many as there are processors. Those that stand still have their threads
    /// and their memory all the same, so there are never many more than others can make.
    pub fn more(&self) -> u32 {
        let can_wait = self.units.values().filter(|unit| unit.can_wait()).count();
        self.rules.lines.min(can_wait as u32)
    }

    /// Cargo wants this compiled. If it `stays`, nobody will say when its metadata is done.
    pub fn arrive(&mut self, id: u64, stays: bool) {
        self.units.insert(id, Unit { threads: 1, splits: stays, ..Default::default() });
    }

    /// From now on another machine may take it: we know all that it needs.
    pub fn offer(&mut self, id: u64) {
        if let Some(unit) = self.units.get_mut(&id) {
            unit.offered = self.others;
        }
    }

    /// Its metadata is done, and only its code is left.
    pub fn coded(&mut self, id: u64, now: Duration) {
        if let Some(unit) = self.units.get_mut(&id) {
            let first = unit.first(now);
            (unit.first, unit.splits) = (Some(first), true);
            unit.offered &= first >= self.rules.least;
        }
    }

    /// It has ended.
    pub fn end(&mut self, id: u64) {
        self.units.remove(&id);
    }

    /// What another machine makes next, or nothing while there is room here. Those that stand still go first, and then
    /// those that seem to have more code.
    pub fn take(&mut self, now: Duration) -> Option<u64> {
        if self.rules.here && self.threads() < self.rules.processors {
            return None;
        }
        let least = self.rules.least;
        let free =
            self.units.iter_mut().filter(|(_, unit)| unit.offered && !unit.elsewhere && unit.first(now) >= least);
        let (id, unit) = free.max_by_key(|(_, unit)| (!unit.works, unit.first(now)))?;
        unit.elsewhere = true;
        Some(*id)
    }

    /// The other machine could not make it, so nobody else tries.
    pub fn failed(&mut self, id: u64) {
        if let Some(unit) = self.units.get_mut(&id) {
            (unit.offered, unit.elsewhere) = (false, false);
        }
    }

    /// There is no other machine any more.
    pub fn alone(&mut self) {
        self.others = false;
        for unit in self.units.values_mut() {
            unit.offered = false;
        }
    }

    /// Gives the processors to whoever needs them most, and says who has to do something.
    pub fn deal(&mut self, now: Duration) -> Vec<(u64, Order)> {
        let Rules { processors, here, .. } = self.rules;
        let mut orders = Vec::new();
        let mut room = processors.saturating_sub(self.units.values().filter(|unit| unit.works).count() as u32);

        let urgent = self.units.values().filter(|unit| !unit.works && !unit.can_wait()).count() as u32;
        let mut waits: Vec<_> = self.units.iter_mut().filter(|(_, unit)| unit.works && unit.can_wait()).collect();
        // First what somebody makes already, and then what somebody would take first.
        waits.sort_by_key(|(_, unit)| (!unit.elsewhere, Reverse(unit.first)));
        for (id, unit) in waits {
            if here && room >= urgent {
                break;
            }
            unit.works = false;
            room += 1;
            orders.push((*id, Order::Stop));
        }

        let need = |unit: &Unit| match unit.begun {
            _ if unit.works => None,
            Some(_) if unit.can_wait() => here.then_some(2),
            Some(_) => Some(0),
            None => Some(1),
        };
        let mut waiting: Vec<_> = self.units.iter().filter_map(|(id, unit)| Some((need(unit)?, *id))).collect();
        waiting.sort_unstable();
        for (_, id) in waiting.into_iter().take(room as usize) {
            let Some(unit) = self.units.get_mut(&id) else { continue };
            unit.works = true;
            orders.push((id, if unit.begun.is_none() { Order::Begin } else { Order::GoOn }));
            unit.begun.get_or_insert(now);
        }

        // With what nobody needs, the others end sooner.
        let mut free = processors.saturating_sub(self.threads());
        let mut makes: Vec<_> = self.units.iter_mut().filter(|(_, unit)| unit.works && unit.splits).collect();
        makes.sort_by_key(|(_, unit)| Reverse(unit.threads));
        let many = makes.len() as u32;
        for ((id, unit), left) in makes.into_iter().zip((1..=many).rev()) {
            let more = (free / left).min(MOST.saturating_sub(unit.threads));
            if more > 0 {
                unit.threads += more;
                free -= more;
                orders.push((*id, Order::More(more)));
            }
        }
        orders
    }
}

#[cfg(test)]
mod tests {
    use super::Order::{Begin, GoOn, More, Stop};
    use super::*;

    fn turns(processors: u32, here: bool) -> Turns {
        Turns::new(Rules { processors, here, least: ms(100), lines: 2 })
    }

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// These arrive, and somebody begins at 0.
    fn arrive(turns: &mut Turns, ids: std::ops::RangeInclusive<u64>) -> Vec<(u64, Order)> {
        ids.for_each(|id| turns.arrive(id, false));
        turns.deal(ms(0))
    }

    #[test]
    fn code_waits_while_others_have_not_begun() {
        let mut turns = turns(2, true);
        assert_eq!(arrive(&mut turns, 1..=4), [(1, Begin), (2, Begin)]);
        turns.offer(1);
        // It has not worked for long enough to be worth it, and then it has.
        assert_eq!(turns.take(ms(50)), None);
        assert_eq!((turns.take(ms(200)), turns.take(ms(200))), (Some(1), None));
        turns.coded(1, ms(300));
        assert_eq!(turns.deal(ms(300)), [(1, Stop), (3, Begin)]);
        // The next one that ends leaves its turn to the one that has not begun, and only then does the first go on. Now
        // both make it.
        turns.end(2);
        assert_eq!(turns.deal(ms(400)), [(4, Begin)]);
        turns.end(3);
        assert_eq!(turns.deal(ms(500)), [(1, GoOn)]);
        // Somebody else comes, and it stands still again.
        turns.arrive(5, false);
        assert_eq!(turns.deal(ms(600)), [(1, Stop), (5, Begin)]);
        for id in [1, 4, 5] {
            turns.end(id);
        }
        assert_eq!((turns.deal(ms(700)), turns.threads()), (vec![], 0));
    }

    #[test]
    fn cargo_begins_more_only_if_something_can_wait() {
        let mut turns = turns(4, true);
        arrive(&mut turns, 1..=4);
        assert_eq!(turns.more(), 0);
        for id in 1..=4 {
            turns.offer(id);
            // Until its metadata is done it cannot, and what took little stays here.
            assert_eq!(turns.more(), u32::from(id > 2) + u32::from(id > 3));
            turns.coded(id, ms(if id == 1 { 50 } else { 200 }));
        }
        assert_eq!((turns.more(), turns.take(ms(200))), (2, Some(4)));
        turns.failed(2);
        turns.end(3);
        assert_eq!(turns.more(), 1);
        // Somebody still makes this one, though nobody takes another.
        turns.alone();
        assert_eq!(turns.more(), 1);
        turns.failed(4);
        assert_eq!(turns.more(), 0);
    }

    #[test]
    fn nothing_leaves_while_there_is_room() {
        let mut turns = turns(4, true);
        assert_eq!(arrive(&mut turns, 1..=1), [(1, Begin)]);
        turns.offer(1);
        assert_eq!(turns.take(ms(200)), None);
        turns.coded(1, ms(200));
        // It gets the threads that nobody else needs, and with them there is no room.
        assert_eq!(turns.deal(ms(200)), [(1, More(3))]);
        assert_eq!(turns.take(ms(300)), Some(1));
        // Whoever comes begins at once, and it only stops when nobody else could make room.
        ids(&mut turns, 2..=4);
        assert_eq!(turns.deal(ms(300)), [(2, Begin), (3, Begin), (4, Begin)]);
        ids(&mut turns, 5..=5);
        assert_eq!(turns.deal(ms(300)), [(1, Stop), (5, Begin)]);
        (2..=5).for_each(|id| turns.end(id));
        assert_eq!((turns.deal(ms(400)), turns.threads()), (vec![(1, GoOn)], 4));
    }

    fn ids(turns: &mut Turns, ids: std::ops::RangeInclusive<u64>) {
        ids.for_each(|id| turns.arrive(id, false));
    }

    #[test]
    fn whoever_stays_has_threads_from_the_beginning() {
        let mut turns = turns(4, true);
        turns.arrive(1, true);
        assert_eq!(turns.deal(ms(0)), [(1, Begin), (1, More(3))]);
        turns.offer(2);
        assert_eq!(turns.take(ms(200)), None);
        turns.arrive(2, true);
        assert_eq!(turns.deal(ms(200)), [(2, Begin)]);
        turns.end(1);
        assert_eq!((turns.deal(ms(200)), turns.threads()), (vec![(2, More(3))], 4));
    }

    #[test]
    fn what_another_machine_could_not_make_goes_first() {
        let mut turns = turns(1, true);
        assert_eq!(arrive(&mut turns, 1..=2), [(1, Begin)]);
        turns.offer(1);
        assert_eq!(turns.take(ms(200)), Some(1));
        turns.coded(1, ms(200));
        assert_eq!(turns.deal(ms(200)), [(1, Stop), (2, Begin)]);
        turns.arrive(3, false);
        turns.failed(1);
        assert_eq!((turns.take(ms(300)), turns.deal(ms(300))), (None, vec![]));
        turns.end(2);
        assert_eq!(turns.deal(ms(400)), [(1, GoOn)]);
        turns.end(1);
        assert_eq!(turns.deal(ms(500)), [(3, Begin)]);
    }

    #[test]
    fn this_machine_can_leave_the_code_to_others() {
        let mut turns = turns(4, false);
        assert_eq!(arrive(&mut turns, 1..=3), [(1, Begin), (2, Begin), (3, Begin)]);
        (1..=3).for_each(|id| turns.offer(id));
        turns.coded(1, ms(200));
        turns.coded(2, ms(300));
        // Nobody waits for their turn, and all the same they stop.
        assert_eq!(turns.deal(ms(300)), [(2, Stop), (1, Stop)]);
        assert_eq!((turns.take(ms(300)), turns.take(ms(300))), (Some(2), Some(1)));
        turns.failed(1);
        assert_eq!(turns.deal(ms(300)), [(1, GoOn), (1, More(2))]);
        // With nobody left it does all by itself.
        turns.end(1);
        turns.failed(2);
        turns.coded(3, ms(400));
        turns.alone();
        assert_eq!(turns.deal(ms(400)), [(2, GoOn), (2, More(1)), (3, More(1))]);
        turns.offer(3);
        assert_eq!((turns.take(ms(500)), turns.threads()), (None, 4));
    }

    #[test]
    fn what_has_little_code_stays() {
        let mut turns = turns(1, true);
        assert_eq!(arrive(&mut turns, 1..=2), [(1, Begin)]);
        turns.offer(1);
        turns.coded(1, ms(99));
        assert_eq!((turns.deal(ms(99)), turns.take(ms(500))), (vec![], None));
    }

    proptest::proptest! {
        /// Whatever happens, no more compilers work than there are processors, nobody waits for one that is free, and in
        /// the end everybody has had their turn.
        #[test]
        fn nobody_is_forgotten(
            processors in 1u32..5, here: bool, steps in proptest::collection::vec((0u8..6, 0u64..12), 0..200),
        ) {
            let mut turns = turns(processors, here);
            let mut works = BTreeMap::<u64, bool>::new();
            let mut hear = |turns: &mut Turns, now: Duration| {
                for (id, order) in turns.deal(now) {
                    match order {
                        Begin => assert_eq!(works.insert(id, true), None),
                        Stop => assert_eq!(works.insert(id, false), Some(true)),
                        GoOn => assert_eq!(works.insert(id, true), Some(false)),
                        More(_) => assert_eq!(works.get(&id), Some(&true)),
                    }
                }
                works.retain(|id, _| turns.units.contains_key(id));
                for (id, unit) in &turns.units {
                    assert_eq!(unit.works, works.get(id) == Some(&true), "{id}: {unit:?}");
                }
                let many = works.values().filter(|works| **works).count() as u32;
                let nobody_waits = turns.units.values().all(|unit| unit.works || (!here && unit.can_wait()));
                assert!(many == processors || (many < processors && nobody_waits), "{turns:?}");
            };
            let mut now = Duration::ZERO;
            for (what, id) in steps {
                now += ms(30);
                let unit = turns.units.get(&id);
                let first_part = unit.is_some_and(|unit| unit.begun.is_some() && unit.first.is_none());
                match what {
                    0 if unit.is_none() => turns.arrive(id, id % 3 == 0),
                    1 if first_part => turns.offer(id),
                    2 if first_part => turns.coded(id, now),
                    3 => drop(turns.take(now)),
                    4 if unit.is_some_and(|unit| unit.elsewhere) => turns.failed(id),
                    5 if unit.is_some_and(|unit| unit.works || unit.elsewhere) => turns.end(id),
                    _ => {}
                }
                hear(&mut turns, now);
            }
            turns.alone();
            hear(&mut turns, now);
            // Now everybody ends, as long as somebody has a turn or is made elsewhere.
            while let Some(id) = turns.units.iter().find(|(_, unit)| unit.works || unit.elsewhere).map(|(id, _)| *id) {
                turns.end(id);
                hear(&mut turns, now);
            }
            proptest::prop_assert!(turns.units.is_empty(), "{turns:?}");
        }
    }
}
