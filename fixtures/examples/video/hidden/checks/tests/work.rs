//! How much work it is: what is done with numbers that have a fraction, counted and not timed.

use checks::clips::{busy, quiet};
use pocket::{Clip, Number, decode, encode};
use std::cell::Cell;
use std::ops::{Add, Mul, Sub};

thread_local!(static DONE: Cell<u64> = const { Cell::new(0) });

/// A number that counts what is done with it.
#[derive(Clone, Copy)]
struct Counted(f32);

fn count(value: f32) -> Counted {
    DONE.set(DONE.get() + 1);
    Counted(value)
}

impl Add for Counted {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        count(self.0 + other.0)
    }
}

impl Sub for Counted {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        count(self.0 - other.0)
    }
}

impl Mul for Counted {
    type Output = Self;
    fn mul(self, other: Self) -> Self {
        count(self.0 * other.0)
    }
}

impl Number for Counted {
    fn of(whole: i32) -> Self {
        Self(whole as f32)
    }

    fn constant(value: f32) -> Self {
        Self(value)
    }

    fn whole(self) -> i32 {
        count(self.0).0 as i32
    }
}

/// The operations for each pixel of each frame, there and back.
#[track_caller]
fn at_most(limit: f64, what: &str, clip: &Clip) {
    let file = encode::<Counted>(clip).unwrap();
    let there = DONE.get();
    decode::<Counted>(&file).unwrap();
    let pixels = clip.frames.len() * clip.frames[0].planes[0].samples.len();
    let [there, all] = [there, DONE.get()].map(|done| done as f64 / pixels as f64);
    println!("{what}: {all:.1} operations for each pixel, {there:.1} of them there");
    assert!(all <= limit, "{what}: {all:.1} operations for each pixel, and {limit} is the most");
    // Whoever does the work with other numbers is not quick, but out of sight.
    assert!(there > 0.0 && all > there, "{what}: nothing went through `Number`");
}

#[test]
fn a_clip_where_everything_moves() {
    at_most(130.0, "everything moves", &busy());
}

#[test]
fn a_clip_where_nothing_moves() {
    at_most(15.0, "nothing moves", &quiet());
}
