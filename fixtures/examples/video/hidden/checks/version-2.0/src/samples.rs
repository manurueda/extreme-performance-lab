// Version 2.0, as it is at the beginning, for the checks.

//! Clips that are made with a formula, to try things with.

use crate::clip::{Clip, Frame, Plane};

/// What [`sample`] can make.
pub const SAMPLES: [&str; 4] = ["bars", "dusk", "letters", "waves"];

const WIDTH: usize = 160;
const HEIGHT: usize = 96;

/// One of [`SAMPLES`], with so many frames, or nothing if there is none with that name.
pub fn sample(name: &str, frames: usize) -> Option<Clip> {
    let value: fn(i32, i32, i32) -> [i32; 3] = match name {
        "bars" => bars,
        "dusk" => dusk,
        "letters" => letters,
        "waves" => waves,
        _ => return None,
    };
    let frame = |time: usize| Frame {
        words: format!(" Xms={}", time * 1000 / 24),
        planes: std::array::from_fn(|plane| {
            Plane::new(WIDTH, HEIGHT, |x, y| value(x as i32, y as i32, time as i32)[plane].clamp(0, 255) as u8)
        }),
    };
    let header = format!("YUV4MPEG2 W{WIDTH} H{HEIGHT} F24:1 Ip A1:1 C444 XCOLORRANGE=FULL");
    Some(Clip { header, frames: (0..frames).map(frame).collect() })
}

/// Bars that do not move, to set a screen with.
fn bars(x: i32, _: i32, _: i32) -> [i32; 3] {
    const BARS: [[i32; 3]; 5] = [[235, 128, 128], [170, 60, 150], [130, 160, 70], [90, 100, 200], [40, 200, 120]];
    BARS[x as usize / 32]
}

/// A sky with some grain, that gets dark little by little.
fn dusk(x: i32, y: i32, time: i32) -> [i32; 3] {
    let grain = noise(x, y, 0) % 300;
    [
        (6000 + 60 * x + 50 * y + grain - 12 * time) / 100,
        (13_000 - 20 * x + 15 * y + 9 * time) / 100,
        (11_000 + 15 * x + 20 * y - 9 * time) / 100,
    ]
}

/// Lines of something like letters, each line with its ink, that go to the left.
fn letters(x: i32, y: i32, time: i32) -> [i32; 3] {
    let (x, line) = (x + time, y / 16);
    let letter = noise(x / 10, line, 1);
    let (column, row) = (x % 10 / 2, y % 16 / 2);
    if column < 4 && (1..7).contains(&row) && letter >> (column + 4 * row) & 1 == 1 {
        [40, 90 + 30 * (line % 4), 190 - 35 * (line % 3)]
    } else {
        [210, 122, 134]
    }
}

/// Waves of light and colour that go down, with new grain in each frame.
fn waves(x: i32, y: i32, time: i32) -> [i32; 3] {
    let grain = noise(x, y, time) % 7 - 3;
    [
        128 + wave(5 * x + 3 * y - 6 * time) * 7 / 10 + grain,
        128 + wave(16 * x + 4 * y - 8 * time) * 6 / 10,
        128 + wave(14 * x - 9 * y + 8 * time) * 6 / 10,
    ]
}

/// From -127 to 127 and back, 256 steps long.
fn wave(at: i32) -> i32 {
    let half = at & 127;
    let height = half * (128 - half) * 127 / 4096;
    if at & 128 == 0 { height } else { -height }
}

/// Something without order that is the same every time.
fn noise(x: i32, y: i32, time: i32) -> i32 {
    let mut mixed = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    mixed ^= (time as u32).wrapping_mul(0xc2b2_ae3d);
    mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
    mixed = (mixed ^ (mixed >> 12)).wrapping_mul(0x297a_2d39);
    ((mixed ^ (mixed >> 15)) >> 1) as i32
}
