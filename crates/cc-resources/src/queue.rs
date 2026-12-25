//! Who has a turn, who waits, and who is next.
//!
//! In the order in which they came. When the first one does not fit yet, others that do may go before it, a few times:
//! after that nobody passes, the turns that are running end, and it fits. So a large one never waits for ever, and
//! until then the machine is not idle because of it.
//!
//! This only decides. It does not read a clock or look at the machine: whoever calls it says how things are.

use lab_core::event::{Pressure, Thermal};
use std::time::Duration;

/// How many may go before somebody who came first.
pub const PASSES: u32 = 4;

/// How long the first one waits when nobody has a turn, and it is only because of what others do with the machine.
pub const PATIENCE: Duration = Duration::from_secs(30);

/// How the machine is, and what we leave of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    /// How many processors there are to give.
    pub cpus: u32,
    /// How much memory there is for whoever asks, now.
    pub memory_available: Option<u64>,
    /// How much of it always stays free.
    pub memory_reserve: u64,
    /// How short of memory the system says it is.
    pub pressure: Option<Pressure>,
    /// How hot it is.
    pub thermal: Option<Thermal>,
    /// How much is free on the disk.
    pub disk_free: Option<u64>,
    /// How much of the disk always stays free.
    pub disk_reserve: u64,
    /// How much of the last seconds was waiting for a disk, from 0 to 1: see [`lab_core::event::HostSample`].
    pub disk_waiting: Option<f64>,
    /// From how much on nobody else begins. Nothing: that is not looked at.
    pub disk_limit: Option<f64>,
}

/// Somebody who waits.
#[derive(Debug, Clone, PartialEq)]
pub struct Waiting {
    /// Their number.
    pub ticket: u64,
    /// How many processors they keep busy for sure.
    pub cpus: u32,
    /// How much memory they may need.
    pub memory: u64,
    /// When they came.
    pub since: Duration,
    /// How many have gone before them.
    pub passed: u32,
    /// Why they wait.
    pub why: String,
}

/// Somebody who has a turn.
#[derive(Debug, Clone, PartialEq)]
pub struct Active {
    /// Their number.
    pub ticket: u64,
    /// How many processors they have for sure.
    pub cpus: u32,
    /// How much memory they said that they may need.
    pub memory: u64,
    /// How much they use now, if somebody knows. It is not free any more, so it is not counted again.
    pub uses: Option<u64>,
    /// When they came.
    pub since: Duration,
    /// When they got their turn.
    pub began: Duration,
}

/// The turns.
#[derive(Debug, Default)]
pub struct Queue {
    waiting: Vec<Waiting>,
    active: Vec<Active>,
    /// Since when nobody has a turn.
    empty: Option<Duration>,
}

impl Queue {
    /// Somebody comes. If they ask for more processors than there are they get them all.
    pub fn arrive(&mut self, ticket: u64, cpus: u32, memory: u64, now: Duration) {
        let why = "just arrived".to_owned();
        self.waiting.push(Waiting { ticket, cpus: cpus.max(1), memory, since: now, passed: 0, why });
    }

    /// Somebody goes, with their turn or without it. Says whether they had it.
    pub fn leave(&mut self, ticket: u64) -> bool {
        self.waiting.retain(|one| one.ticket != ticket);
        let before = self.active.len();
        self.active.retain(|one| one.ticket != ticket);
        self.active.len() < before
    }

    /// Says how much memory somebody uses now.
    pub fn uses(&mut self, ticket: u64, memory: u64) {
        if let Some(one) = self.active.iter_mut().find(|one| one.ticket == ticket) {
            one.uses = Some(memory);
        }
    }

    /// Those that wait, in their order.
    pub fn waiting(&self) -> &[Waiting] {
        &self.waiting
    }

    /// Those that have a turn.
    pub fn active(&self) -> &[Active] {
        &self.active
    }

    /// How many processors are promised.
    pub fn reserved(&self) -> u32 {
        self.active.iter().map(|one| one.cpus).sum()
    }

    /// Gives a turn to everybody who can have it now, and says to whom.
    pub fn admit(&mut self, room: &Room, now: Duration) -> Vec<Active> {
        if self.active.is_empty() {
            self.empty.get_or_insert(now);
        } else {
            self.empty = None;
        }
        let mut granted = Vec::new();
        let mut at = 0;
        // Once somebody has been passed too often, those behind wait for them.
        let mut closed = false;
        while at < self.waiting.len() {
            let problem =
                if closed { Some("somebody before has waited too long".to_owned()) } else { self.fits(at, room, now) };
            match problem {
                None => {
                    let one = self.waiting.remove(at);
                    for before in &mut self.waiting[..at] {
                        before.passed += 1;
                    }
                    closed = self.waiting[..at].iter().any(|before| before.passed >= PASSES);
                    let active = Active {
                        ticket: one.ticket,
                        cpus: one.cpus.min(room.cpus.max(1)),
                        memory: one.memory,
                        uses: None,
                        since: one.since,
                        began: now,
                    };
                    self.empty = None;
                    self.active.push(active.clone());
                    granted.push(active);
                }
                Some(why) => {
                    closed |= self.waiting[at].passed >= PASSES;
                    self.waiting[at].why = why;
                    at += 1;
                }
            }
        }
        granted
    }

    /// Why this one cannot have a turn yet.
    fn fits(&self, at: usize, room: &Room, now: Duration) -> Option<String> {
        let one = &self.waiting[at];
        let cpus = room.cpus.max(1);
        let left = cpus.saturating_sub(self.reserved());
        if one.cpus.min(cpus) > left {
            return Some(format!("{left} of {cpus} processors are free, and it asks for {}", one.cpus));
        }
        let problem = self.machine(one, room)?;
        // When it is not because of any of ours, waiting may not help. The first one goes in after a while.
        let waited = self.empty.map(|empty| now.saturating_sub(empty.max(one.since)));
        let enough = at == 0 && self.active.is_empty() && waited.is_some_and(|waited| waited >= PATIENCE);
        (!enough).then_some(problem)
    }

    /// Why the machine does not want one more like this.
    fn machine(&self, one: &Waiting, room: &Room) -> Option<String> {
        if room.disk_free.is_some_and(|free| free < room.disk_reserve) {
            return Some(format!("less than {} of the disk are free", size(room.disk_reserve)));
        }
        if room.pressure.is_some_and(|pressure| pressure > Pressure::Normal) {
            return Some("the system is short of memory".to_owned());
        }
        if room.thermal.is_some_and(|thermal| thermal >= Thermal::Serious) {
            return Some("the machine is too hot".to_owned());
        }
        // Only while a turn of ours can be the reason. What others do with the disk may never end.
        if let (Some(waiting), Some(limit), false) = (room.disk_waiting, room.disk_limit, self.active.is_empty())
            && waiting >= limit
        {
            return Some(format!("the disk is too busy: {:.0}% of the time is waiting for it", waiting * 100.0));
        }
        let available = room.memory_available?;
        // What those with a turn may still take is not free, even if nobody has it yet.
        let promised: u64 =
            self.active.iter().map(|active| active.memory.saturating_sub(active.uses.unwrap_or(0))).sum();
        let left = available.saturating_sub(room.memory_reserve).saturating_sub(promised);
        (one.memory > left).then(|| format!("{} of memory are left, and it asks for {}", size(left), size(one.memory)))
    }
}

/// A size as people write it.
pub fn size(bytes: u64) -> String {
    let mut value = bytes as f64;
    for unit in ["B", "KiB", "MiB"] {
        if value < 1024.0 {
            return if unit == "B" { format!("{bytes} B") } else { format!("{value:.0} {unit}") };
        }
        value /= 1024.0;
    }
    format!("{value:.1} GiB")
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const GIB: u64 = 1 << 30;

    fn room(cpus: u32) -> Room {
        Room {
            cpus,
            memory_available: Some(32 * GIB),
            memory_reserve: 2 * GIB,
            pressure: Some(Pressure::Normal),
            thermal: Some(Thermal::Nominal),
            disk_free: Some(100 * GIB),
            disk_reserve: GIB,
            disk_waiting: Some(0.1),
            disk_limit: Some(0.8),
        }
    }

    fn at(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn tickets(granted: &[Active]) -> Vec<u64> {
        granted.iter().map(|one| one.ticket).collect()
    }

    #[test]
    fn in_order_while_they_fit() {
        let mut queue = Queue::default();
        (1..=5).for_each(|ticket| queue.arrive(ticket, 2, GIB, at(0)));
        assert_eq!(tickets(&queue.admit(&room(8), at(0))), [1, 2, 3, 4]);
        assert!(queue.waiting()[0].why.contains("0 of 8"), "{:?}", queue.waiting());
        assert!(queue.leave(2));
        assert!(!queue.leave(2));
        assert_eq!(tickets(&queue.admit(&room(8), at(1))), [5]);
    }

    #[test]
    fn a_large_one_is_passed_a_few_times_and_no_more() {
        let mut queue = Queue::default();
        queue.arrive(1, 1, 0, at(0));
        queue.arrive(2, 8, 0, at(0));
        assert_eq!(tickets(&queue.admit(&room(8), at(0))), [1]);
        // Small ones come all the time, and each one ends before the next one comes.
        let mut passed = 0;
        for ticket in 3..50 {
            queue.arrive(ticket, 1, 0, at(ticket));
            let granted = queue.admit(&room(8), at(ticket));
            passed += granted.len();
            granted.iter().for_each(|one| assert!(queue.leave(one.ticket)));
        }
        assert_eq!(passed, PASSES as usize);
        queue.leave(1);
        assert_eq!(tickets(&queue.admit(&room(8), at(60)))[0], 2);
    }

    #[test]
    fn who_asks_for_more_than_there_is_gets_it_all() {
        let mut queue = Queue::default();
        queue.arrive(1, 100, 0, at(0));
        assert_eq!(queue.admit(&room(8), at(0))[0].cpus, 8);
    }

    #[test]
    fn memory_that_was_promised_is_not_free() {
        let mut queue = Queue::default();
        queue.arrive(1, 1, 20 * GIB, at(0));
        queue.arrive(2, 1, 20 * GIB, at(0));
        assert_eq!(tickets(&queue.admit(&room(8), at(0))), [1]);
        assert!(queue.waiting()[0].why.contains("10.0 GiB"), "{:?}", queue.waiting());
        // It has taken what it said, so what is free now is really free.
        queue.uses(1, 20 * GIB);
        assert_eq!(tickets(&queue.admit(&room(8), at(1))), [2]);
    }

    #[test]
    fn a_machine_that_suffers_takes_nobody_until_it_has_waited_enough() {
        let bad = [
            Room { pressure: Some(Pressure::Warning), ..room(8) },
            Room { thermal: Some(Thermal::Serious), ..room(8) },
            Room { disk_free: Some(1), ..room(8) },
            Room { memory_available: Some(0), ..room(8) },
        ];
        for bad in bad {
            let mut queue = Queue::default();
            queue.arrive(1, 1, GIB, at(0));
            queue.arrive(2, 1, GIB, at(0));
            assert!(queue.admit(&bad, at(0)).is_empty(), "{bad:?}");
            assert!(queue.admit(&bad, at(29)).is_empty(), "{bad:?}");
            // Nobody of ours is there, so it will not get better because of us. One goes, and the other one waits.
            assert_eq!(tickets(&queue.admit(&bad, at(30))), [1], "{bad:?}");
            assert!(queue.admit(&bad, at(90)).is_empty(), "{bad:?}");
        }
    }

    #[test]
    fn what_the_system_does_not_say_is_not_in_the_way() {
        let known = Room { memory_available: None, pressure: None, thermal: None, disk_free: None, ..room(2) };
        let unknown = Room { disk_waiting: None, ..known };
        let mut queue = Queue::default();
        queue.arrive(1, 1, u64::MAX, at(0));
        queue.arrive(2, 1, u64::MAX, at(0));
        assert_eq!(queue.admit(&unknown, at(0)).len(), 2);
    }

    #[test]
    fn a_busy_disk_holds_the_next_one_and_never_the_first() {
        let busy = Room { disk_waiting: Some(0.85), ..room(8) };
        let mut queue = Queue::default();
        (1..=3).for_each(|ticket| queue.arrive(ticket, 1, GIB, at(0)));
        // Nobody of ours is there, so it is not ours, and the first one does not wait at all.
        assert_eq!(tickets(&queue.admit(&busy, at(0))), [1]);
        assert_eq!(queue.waiting()[0].why, "the disk is too busy: 85% of the time is waiting for it");
        assert!(queue.admit(&busy, at(900)).is_empty());
        queue.leave(1);
        assert_eq!(tickets(&queue.admit(&busy, at(901))), [2]);
        // A little less is fine, and so is all of it for whoever does not want this.
        assert_eq!(tickets(&queue.admit(&Room { disk_waiting: Some(0.79), ..busy }, at(902))), [3]);
        queue.arrive(4, 1, GIB, at(903));
        assert_eq!(tickets(&queue.admit(&Room { disk_waiting: Some(1.0), disk_limit: None, ..busy }, at(903))), [4]);
    }

    #[test]
    fn sizes() {
        assert_eq!(size(5), "5 B");
        assert_eq!(size(1536 << 10), "2 MiB");
        assert_eq!(size(3 << 29), "1.5 GiB");
    }

    proptest! {
        /// Whatever comes and goes: never more processors than there are, nobody is passed too often, and in the end
        /// everybody has had their turn.
        #[test]
        fn nobody_is_forgotten(asks in prop::collection::vec((1_u32..12, 0_u64..40), 1..60), leave in any::<u64>()) {
            let (mut queue, room) = (Queue::default(), room(8));
            let (mut served, mut clock) = (std::collections::BTreeSet::new(), 0);
            for (ticket, (cpus, gib)) in asks.iter().enumerate() {
                queue.arrive(ticket as u64, *cpus, gib * GIB, at(clock));
            }
            while !queue.waiting().is_empty() {
                for one in queue.admit(&room, at(clock)) {
                    prop_assert!(served.insert(one.ticket));
                }
                prop_assert!(queue.reserved() <= 8);
                prop_assert!(queue.waiting().iter().all(|one| one.passed <= PASSES));
                if let Some(one) = queue.active().get((leave % 5) as usize).or(queue.active().first()) {
                    let ticket = one.ticket;
                    queue.leave(ticket);
                }
                clock += 10;
                prop_assert!(clock < 100_000, "somebody waits for ever: {:?}", queue.waiting());
            }
            prop_assert_eq!(served.len(), asks.len());
        }
    }
}
