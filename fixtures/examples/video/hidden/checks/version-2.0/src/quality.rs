// Version 2.0, as it is at the beginning, for the checks.

//! How much a clip looks like another one.

use crate::clip::{Clip, Plane};

/// How much a frame looks like the same one of the other clip, for each plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quality {
    /// In dB. 99 is the same.
    pub psnr: [f64; 3],
    /// 1 is the same.
    pub ssim: [f64; 3],
}

/// Compares each frame of a clip with the one of the original.
pub fn compare(original: &Clip, other: &Clip) -> Result<Vec<Quality>, String> {
    if original.size()? != other.size()? {
        return Err("they are not as large".to_owned());
    }
    if original.frames.len() != other.frames.len() {
        return Err(format!("one has {} frames and the other {}", original.frames.len(), other.frames.len()));
    }
    let frames = original.frames.iter().zip(&other.frames);
    let quality = frames.map(|(one, other)| Quality {
        psnr: std::array::from_fn(|at| psnr(&one.planes[at], &other.planes[at])),
        ssim: std::array::from_fn(|at| ssim(&one.planes[at], &other.planes[at])),
    });
    Ok(quality.collect())
}

fn psnr(one: &Plane, other: &Plane) -> f64 {
    let squares = one.samples.iter().zip(&other.samples).map(|(one, other)| f64::from(one.abs_diff(*other)).powi(2));
    let mean = squares.sum::<f64>() / one.samples.len() as f64;
    if mean == 0.0 { 99.0 } else { 10.0 * (255.0 * 255.0 / mean).log10() }
}

/// The mean of windows of 8 by 8, one every four samples.
fn ssim(one: &Plane, other: &Plane) -> f64 {
    let (mut sum, mut windows) = (0.0, 0.0);
    for top in (0..one.height.saturating_sub(7).max(1)).step_by(4) {
        for left in (0..one.width.saturating_sub(7).max(1)).step_by(4) {
            let places = (0..64).map(|at| (left as isize + at % 8, top as isize + at / 8));
            let pairs = places.map(|(x, y)| (f64::from(one.at(x, y)), f64::from(other.at(x, y))));
            sum += window(pairs);
            windows += 1.0;
        }
    }
    sum / windows
}

fn window(pairs: impl Iterator<Item = (f64, f64)>) -> f64 {
    let (mut a, mut b, mut aa, mut bb, mut ab) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (one, other) in pairs {
        a += one / 64.0;
        b += other / 64.0;
        aa += one * one / 64.0;
        bb += other * other / 64.0;
        ab += one * other / 64.0;
    }
    let (first, second) = ((0.01f64 * 255.0).powi(2), (0.03f64 * 255.0).powi(2));
    let (light, shape) = ((2.0 * a * b + first) / (a * a + b * b + first), 2.0 * (ab - a * b) + second);
    light * shape / (aa - a * a + bb - b * b + second)
}
