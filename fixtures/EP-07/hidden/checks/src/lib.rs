//! What the checks need: the slow way to say it, which is how it was at the beginning, and bookings to try.

pub mod slow;

/// Numbers that look like chance and are the same every time (SplitMix64).
pub struct Chance(pub u64);

impl Chance {
    pub fn draw(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    pub fn below(&mut self, limit: u64) -> u64 {
        self.draw() % limit
    }
}

/// How bookings are.
#[derive(Clone, Copy)]
pub struct Shape {
    pub bookings: usize,
    pub resources: u64,
    /// The day is this long.
    pub day: u64,
    pub longest: u64,
    pub words: u64,
}

pub fn bookings(chance: &mut Chance, shape: Shape) -> Vec<dayplan::Booking<dayplan::Minute>> {
    use dayplan::{Booking, Minute};
    let one = |_| {
        let start = chance.below(shape.day) as i64 - 60;
        let label = format!(
            "{}{}{}{}",
            ["", " ", "_"][chance.below(3) as usize],
            ["Müller", "MÜLLER", "müller"][chance.below(3) as usize],
            [" ", "-", "_", " - "][chance.below(4) as usize],
            chance.below(shape.words),
        );
        Booking {
            resource: chance.below(shape.resources) as u32 * 7,
            start: Minute(start),
            end: Minute(start + 1 + chance.below(shape.longest) as i64),
            load: chance.below(5) * 100,
            label,
        }
    };
    (0..shape.bookings).map(one).collect()
}
