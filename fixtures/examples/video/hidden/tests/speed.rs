// As at the beginning: it is put back.

//! How much work it is. It is counted and not timed: the machines that test this are never idle.

use pocket::{Clip, Number, decode, encode, sample};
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

/// Operations for each pixel of each frame, there and back.
fn work(clip: &Clip) -> f64 {
    let before = DONE.get();
    let file = encode::<Counted>(clip).unwrap();
    let back = decode::<Counted>(&file).unwrap();
    let pixels: usize = back.frames.iter().map(|frame| frame.planes[0].samples.len()).sum();
    (DONE.get() - before) as f64 / pixels as f64
}

#[test]
fn a_clip_where_everything_moves_is_quick() {
    let work = work(&sample("waves", 48).unwrap());
    assert!(work <= 130.0, "{work:.1} operations for each pixel");
}

#[test]
fn a_clip_where_nothing_moves_is_much_quicker() {
    // It has grain, but always the same.
    let mut clip = sample("dusk", 48).unwrap();
    let first = clip.frames[0].planes.clone();
    clip.frames.iter_mut().for_each(|frame| frame.planes = first.clone());
    let work = work(&clip);
    assert!(work <= 15.0, "{work:.1} operations for each pixel");
}
