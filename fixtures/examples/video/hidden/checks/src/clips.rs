//! Clips that are not in the repository, each with something else in it. All of them are formulas.

use pocket::{Clip, Frame, Plane};

/// Makes a clip.
pub type Make = fn() -> Clip;

/// What each clip is called, and how to make it.
pub const CLIPS: [(&str, Make); 5] =
    [("dawn", dawn), ("signs", signs), ("silk", silk), ("flags", flags), ("rain", rain)];

fn clip(width: usize, height: usize, frames: usize, value: impl Fn(i32, i32, i32) -> [i32; 3]) -> Clip {
    let frame = |time: usize| Frame {
        // The times are not regular, so nobody can work them out.
        words: format!(" Xms={} Xtake={}", time * 40 + time * time % 7, time / 20),
        planes: std::array::from_fn(|plane| {
            Plane::new(width, height, |x, y| value(x as i32, y as i32, time as i32)[plane].clamp(0, 255) as u8)
        }),
    };
    let header = format!("YUV4MPEG2 W{width} H{height} F25:1 Ip A1:1 C444 XCOLORRANGE=FULL Xshot=7");
    Clip { header, frames: (0..frames).map(frame).collect() }
}

/// Fog that gets lighter so slowly that no frame is much unlike the one before. It goes on after a frame that needs no
/// other.
fn dawn() -> Clip {
    clip(96, 64, 60, |x, y, time| {
        let grain = noise(x, y, 77) % 250;
        [
            (4500 + 95 * x + 70 * y + grain + 13 * time) / 100,
            (14_500 - 35 * x + 25 * y - 10 * time) / 100,
            (10_500 + 30 * x - 20 * y + 10 * time) / 100,
        ]
    })
}

/// Something like letters, with and without colour, that go up and to the right. No side is a whole number of blocks.
fn signs() -> Clip {
    clip(99, 71, 26, |x, y, time| {
        let (x, y) = (x + 300 - time, y + time);
        let letter = noise(x / 14, y / 18, 5);
        let (column, row) = (x % 14 / 2, y % 18 / 2);
        let ink = column < 5 && row < 6 && letter >> (column + 5 * row) & 1 == 1;
        match (ink, y / 18 % 3) {
            (false, _) => [30, 134, 120],
            (true, 0) => [225, 128, 128],
            (true, 1) => [150, 70, 190],
            (true, _) => [180, 170, 80],
        }
    })
}

/// Waves of colour that are narrow, over light that hardly changes.
fn silk() -> Clip {
    clip(112, 80, 24, |x, y, time| {
        [
            120 + wave(2 * x + 3 * y + 3 * time) / 3,
            128 + wave(18 * x - 3 * y + 7 * time) * 7 / 10,
            128 + wave(15 * x + 8 * y - 5 * time) * 7 / 10,
        ]
    })
}

/// Large patches of strong colours that go slowly to the side.
fn flags() -> Clip {
    const COLOURS: [[i32; 3]; 4] = [[80, 220, 100], [160, 40, 140], [110, 90, 225], [200, 140, 36]];
    clip(80, 80, 24, |x, y, time| COLOURS[((x + time / 2) / 27 + y / 40) as usize % 4])
}

/// Grain that is another one in each frame, over a slope. Nothing in it can be kept from one frame to the next.
fn rain() -> Clip {
    clip(64, 48, 24, |x, y, time| {
        let grain = |of: i32| noise(x + 1000 * of, y, time) % 41 - 20;
        [70 + 2 * x + grain(0), 110 + y / 2 + grain(1) / 2, 150 - x / 2 + grain(2) / 2]
    })
}

/// A clip where every frame has its number written in it, in squares that are light or dark. See [`number_in`].
pub fn numbered() -> Clip {
    clip(64, 32, 101, |x, y, time| {
        let bit = x / 16 + 4 * (y / 16);
        [if time >> bit & 1 == 1 { 220 } else { 35 }, 128, 128]
    })
}

/// The number that is written in a frame of [`numbered`].
pub fn number_in(frame: &Frame) -> usize {
    (0..8).filter(|bit| frame.planes[0].at(bit % 4 * 16 + 8, bit / 4 * 16 + 8) > 128).map(|bit| 1 << bit).sum()
}

/// All of it moves.
pub fn busy() -> Clip {
    clip(128, 96, 48, |x, y, time| {
        let grain = |of: i32| noise(x + 1000 * of, y, time) % 21 - 10;
        [
            128 + wave(7 * x + 11 * y - 9 * time) / 2 + grain(0),
            128 + wave(9 * x - 5 * y + 9 * time) / 2 + grain(1),
            128 + wave(3 * x + 12 * y + 11 * time) / 2 + grain(2),
        ]
    })
}

/// None of it moves.
pub fn quiet() -> Clip {
    clip(128, 96, 48, |x, y, _| [60 + x + noise(x, y, 3) % 9, 90 + y / 2, 160 - x / 2])
}

/// From -127 to 127 and back, 256 steps long.
fn wave(at: i32) -> i32 {
    let half = at & 127;
    let height = half * (128 - half) * 127 / 4096;
    if at & 128 == 0 { height } else { -height }
}

fn noise(x: i32, y: i32, time: i32) -> i32 {
    let mut mixed = (x as u64) << 40 ^ (y as u64) << 20 ^ time as u64;
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((mixed ^ (mixed >> 31)) >> 34) as i32
}
