//! Version 1.6, from before somebody made it faster: every wave of a block from all of its samples, and nothing left out.
//! It has nothing of the program that is checked but the types of what goes in and comes out.

use pocket::{Clip, Frame, Plane};

/// Samples in rows, with what is outside as the nearest one inside.
struct Grid {
    width: usize,
    height: usize,
    samples: Vec<i32>,
}

impl Grid {
    fn new(width: usize, height: usize, value: impl Fn(isize, isize) -> i32) -> Self {
        let samples = (0..width * height).map(|at| value((at % width) as isize, (at / width) as isize)).collect();
        Self { width, height, samples }
    }

    fn at(&self, x: isize, y: isize) -> i32 {
        let (x, y) = (x.clamp(0, self.width as isize - 1), y.clamp(0, self.height as isize - 1));
        self.samples[y as usize * self.width + x as usize]
    }

    /// Whole blocks of 8 by 8, as they are in the file.
    fn in_blocks(&self) -> Self {
        Self::new(self.width.next_multiple_of(8), self.height.next_multiple_of(8), |x, y| self.at(x, y))
    }
}

fn nearest(value: f32) -> i32 {
    value.round() as i32
}

/// Changes the range around a middle, or from an end.
fn stretch(value: i32, gain: f32, from: i32, to: i32) -> i32 {
    (to + nearest((value - from) as f32 * gain)).clamp(0, 255)
}

/// One wave of a block, seen in one of its samples.
fn wave(at: usize, x: usize, y: usize) -> f32 {
    const HALVES: [f32; 9] =
        [0.5, 0.490_392_64, 0.461_939_77, 0.415_734_8, 0.353_553_4, 0.277_785_12, 0.191_341_72, 0.097_545_16, 0.0];
    let one = |wave: usize, at: usize| {
        if wave == 0 {
            return HALVES[4];
        }
        // The cosine of so many sixteenths of half a turn.
        match (2 * at + 1) * wave % 32 {
            angle @ 0..=8 => HALVES[angle],
            angle @ 9..=16 => -HALVES[16 - angle],
            angle @ 17..=24 => -HALVES[angle - 16],
            angle => HALVES[32 - angle],
        }
    };
    one(at % 8, x) * one(at / 8, y)
}

struct Codec {
    /// The place of each wave in its block, from the slowest to the fastest, and its step.
    waves: Vec<(usize, i32)>,
    /// Each wave in each sample.
    shapes: Vec<[f32; 64]>,
}

impl Codec {
    fn new(coarse: i32) -> Self {
        let mut waves: Vec<usize> = (0..64).collect();
        waves.sort_by_key(|at| (at % 8 + at / 8, at / 8));
        let step = |at: usize| (((8 + 2 * (at % 8 + at / 8) as i32) * coarse + 8) / 16).max(1);
        Self {
            shapes: waves.iter().map(|wave_at| std::array::from_fn(|at| wave(*wave_at, at % 8, at / 8))).collect(),
            waves: waves.into_iter().map(|at| (at, step(at))).collect(),
        }
    }

    fn levels(&self, block: &[i32; 64]) -> Vec<i32> {
        let size =
            |shape: &[f32; 64]| shape.iter().zip(block).map(|(shape, sample)| shape * *sample as f32).sum::<f32>();
        self.shapes.iter().zip(&self.waves).map(|(shape, (_, step))| nearest(size(shape) / *step as f32)).collect()
    }

    /// Adds what the levels say to the block of this corner.
    fn add(&self, grid: &mut Grid, corner: (usize, usize), levels: &[i32]) {
        for at in 0..64 {
            let waves = self.shapes.iter().zip(&self.waves).zip(levels);
            let more: f32 = waves.map(|((shape, (_, step)), level)| shape[at] * (level * step) as f32).sum();
            let sample = &mut grid.samples[(corner.1 + at / 8) * grid.width + corner.0 + at % 8];
            *sample = (*sample + nearest(more)).clamp(0, 255);
        }
    }
}

fn grey(width: usize, height: usize) -> [Grid; 3] {
    let plane = |width, height| Grid::new(width, height, |_, _| 128).in_blocks();
    let (columns, rows) = (width.div_ceil(2), height.div_ceil(2));
    [plane(width, height), plane(columns, rows), plane(columns, rows)]
}

fn corners(grid: &Grid) -> Vec<(usize, usize)> {
    (0..grid.height).step_by(8).flat_map(|y| (0..grid.width).step_by(8).map(move |x| (x, y))).collect()
}

fn into_file(frame: &Frame) -> [Grid; 3] {
    std::array::from_fn(|at| {
        let plane = &frame.planes[at];
        let whole = Grid {
            width: plane.width,
            height: plane.height,
            samples: plane.samples.iter().copied().map(i32::from).collect(),
        };
        if at == 0 {
            return Grid::new(whole.width, whole.height, |x, y| stretch(whole.at(x, y), 219.0 / 255.0, 0, 16))
                .in_blocks();
        }
        let small = Grid::new(whole.width.div_ceil(2), whole.height.div_ceil(2), |x, y| {
            // Around the left column, and between the two rows.
            let row = |y| whole.at(2 * x - 1, y) + 2 * whole.at(2 * x, y) + whole.at(2 * x + 1, y);
            let value = nearest((row(2 * y) + row(2 * y + 1)) as f32 / 8.0);
            stretch(value, 224.0 / 255.0, 128, 128)
        });
        small.in_blocks()
    })
}

fn onto_screen(shown: &[Grid; 3], width: usize, height: usize) -> [Plane; 3] {
    std::array::from_fn(|at| {
        let grid = &shown[at];
        Plane::new(width, height, |x, y| {
            let (x, y) = (x as isize, y as isize);
            if at == 0 {
                return stretch(grid.at(x, y), 255.0 / 219.0, 16, 0) as u8;
            }
            let row = |y| grid.at(x / 2, y) + grid.at((x + 1) / 2, y);
            let far = if y % 2 == 0 { y / 2 - 1 } else { y / 2 + 1 };
            let value = nearest((3 * row(y / 2) + row(far)) as f32 / 8.0);
            stretch(value, 255.0 / 224.0, 128, 128) as u8
        })
    })
}

fn put(file: &mut Vec<u8>, mut number: usize) {
    while number >= 128 {
        file.push((number % 128 + 128) as u8);
        number /= 128;
    }
    file.push(number as u8);
}

fn put_text(file: &mut Vec<u8>, text: &str) {
    put(file, text.len());
    file.extend(text.bytes());
}

/// The file that 1.6 makes.
pub fn encode(clip: &Clip) -> Vec<u8> {
    let (width, height) = (clip.frames[0].planes[0].width, clip.frames[0].planes[0].height);
    let mut file = b"POCKET1\n".to_vec();
    put_text(&mut file, &clip.header);
    put(&mut file, 16);
    put(&mut file, clip.frames.len());
    let codec = Codec::new(16);
    let mut shown = grey(width, height);
    for (number, frame) in clip.frames.iter().enumerate() {
        put_text(&mut file, &frame.words);
        put(&mut file, usize::from(number % 48 == 0));
        if number % 48 == 0 {
            shown = grey(width, height);
        }
        for (now, shown) in into_file(frame).iter().zip(&mut shown) {
            for (x, y) in corners(now) {
                let levels = codec.levels(&std::array::from_fn(|at| {
                    let at = (y + at / 8) * now.width + x + at % 8;
                    now.samples[at] - shown.samples[at]
                }));
                put(&mut file, levels.iter().filter(|level| **level != 0).count());
                let mut zeros = 0;
                for level in &levels {
                    if *level == 0 {
                        zeros += 1;
                        continue;
                    }
                    put(&mut file, zeros);
                    put(&mut file, if *level < 0 { -2 * level - 1 } else { 2 * level } as usize);
                    zeros = 0;
                }
                codec.add(shown, (x, y), &levels);
            }
        }
    }
    file
}

fn take(file: &mut &[u8]) -> usize {
    let (mut number, mut shift) = (0, 0);
    loop {
        let (first, rest) = file.split_first().expect("1.6 finds that the file is cut");
        *file = rest;
        number |= usize::from(first % 128) << shift;
        shift += 7;
        if *first < 128 {
            return number;
        }
    }
}

fn take_text(file: &mut &[u8]) -> String {
    let long = take(file);
    let (text, rest) = file.split_at_checked(long).expect("1.6 finds that the file is cut");
    *file = rest;
    String::from_utf8(text.to_vec()).expect("1.6 cannot read a text")
}

/// The clip that 1.6 shows. It ends the test if 1.6 could not read the file.
pub fn decode(file: &[u8], width: usize, height: usize) -> Clip {
    let mut file = file.strip_prefix(b"POCKET1\n").expect("1.6 does not know what this is");
    let file = &mut file;
    let header = take_text(file);
    let codec = Codec::new(take(file) as i32);
    let mut shown = grey(width, height);
    let frames = (0..take(file))
        .map(|_| {
            let words = take_text(file);
            if take(file) == 1 {
                shown = grey(width, height);
            }
            for plane in &mut shown {
                for corner in corners(plane) {
                    let mut levels = [0; 64];
                    let mut at = 0;
                    let many = take(file);
                    for _ in 0..many {
                        at += take(file);
                        let level = take(file) as i32;
                        levels[at] = if level % 2 == 0 { level / 2 } else { -(level + 1) / 2 };
                        at += 1;
                    }
                    if many > 0 {
                        codec.add(plane, corner, &levels);
                    }
                }
            }
            Frame { words, planes: onto_screen(&shown, width, height) }
        })
        .collect();
    assert!(file.is_empty(), "1.6 finds something behind the last frame");
    Clip { header, frames }
}
